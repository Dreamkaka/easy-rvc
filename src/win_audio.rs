//! Windows Core Audio endpoint enumeration, one-click default microphone hijacking/restoration
//! via IPolicyConfig, VB-CABLE detection/silent install, and HWND hide/show for system tray.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

type RoleDefaults = [Option<String>; 3];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicRouteBackup {
    cable_id: String,
    previous: RoleDefaults,
}

impl MicRouteBackup {
    pub fn from_legacy(cable_id: String, original: &str) -> Self {
        Self { cable_id, previous: std::array::from_fn(|_| Some(original.into())) }
    }
}

fn defaults_to_restore<'a>(
    previous: &'a RoleDefaults,
    current: &RoleDefaults,
    cable_id: &str,
) -> impl Iterator<Item = (usize, &'a str)> + 'a {
    let still_using_cable = current.each_ref().map(|id| id.as_deref() == Some(cable_id));
    previous.iter().enumerate().filter_map(move |(index, original)| {
        let original = original.as_deref()?;
        still_using_cable[index].then_some((index, original))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioEndpoint {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_virtual_cable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AudioEnvironment {
    pub capture_devices: Vec<AudioEndpoint>,
    pub render_devices: Vec<AudioEndpoint>,
    pub vbcable_render: Option<AudioEndpoint>,
    pub vbcable_capture: Option<AudioEndpoint>,
}

impl AudioEnvironment {
    pub fn has_vbcable(&self) -> bool {
        self.vbcable_render.is_some() && self.vbcable_capture.is_some()
    }

    pub fn physical_mics(&self) -> Vec<&AudioEndpoint> {
        self.capture_devices
            .iter()
            .filter(|d| !d.is_virtual_cable)
            .collect()
    }

    pub fn default_physical_mic(&self) -> Option<&AudioEndpoint> {
        let is_likely_virtual_or_dummy = |name: &str| {
            let low = name.to_lowercase();
            low.contains("virtual")
                || low.contains("uu远程")
                || low.contains("steam")
                || low.contains("voicemeeter")
                || low.contains("stereo mix")
                || low.contains("立体声混音")
                || low.contains("(mic device)")
        };

        // 1. Prefer current Windows default capture device if it's a real physical mic
        self.capture_devices
            .iter()
            .find(|d| d.is_default && !d.is_virtual_cable && !is_likely_virtual_or_dummy(&d.name))
            // 2. Otherwise prefer any real hardware mic (e.g. HyperX / Realtek / USB headset)
            .or_else(|| {
                self.capture_devices
                    .iter()
                    .find(|d| !d.is_virtual_cable && !is_likely_virtual_or_dummy(&d.name))
            })
            // 3. Fallback to any non-VB-CABLE capture device
            .or_else(|| self.capture_devices.iter().find(|d| !d.is_virtual_cable))
    }

    pub fn default_physical_speaker(&self) -> Option<&AudioEndpoint> {
        self.render_devices
            .iter()
            .find(|d| d.is_default && !d.is_virtual_cable)
            .or_else(|| self.render_devices.iter().find(|d| !d.is_virtual_cable))
    }
}

fn is_vbcable_name(name: &str) -> bool {
    let low = name.to_lowercase();
    low.contains("vb-audio virtual cable")
        || low.contains("cable input")
        || low.contains("cable output")
        || low.contains("cable in 16ch")
        || low.contains("easy-rvc")
}

fn is_vbcable_16ch(name: &str) -> bool {
    let low = name.to_lowercase();
    low.contains("16ch") && (low.contains("cable") || low.contains("vb-audio"))
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Devices::FunctionDiscovery::{
        PKEY_DeviceInterface_FriendlyName, PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
        IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
        STGM_READ,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
    };
    use windows_core::{interface, GUID, HRESULT, PCWSTR, PWSTR};

    // Standard Windows Vista+ undocumented IPolicyConfig interface for setting default audio device
    const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

    struct ComApartment(bool);

    impl ComApartment {
        fn enter() -> Self {
            Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() })
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: windows_core::IUnknown {
        fn get_mix_format(&self, device_name: PCWSTR, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn get_device_format(&self, device_name: PCWSTR, default: i32, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn reset_device_format(&self, device_name: PCWSTR) -> HRESULT;
        fn set_device_format(&self, device_name: PCWSTR, endpoint_fmt: *mut core::ffi::c_void, mix_fmt: *mut core::ffi::c_void) -> HRESULT;
        fn get_processing_period(&self, device_name: PCWSTR, default: i32, default_period: *mut i64, min_period: *mut i64) -> HRESULT;
        fn set_processing_period(&self, device_name: PCWSTR, period: *mut i64) -> HRESULT;
        fn get_share_mode(&self, device_name: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
        fn set_share_mode(&self, device_name: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
        fn get_property_value(
            &self,
            device_name: PCWSTR,
            b_fx_store: i32,
            key: *const windows::Win32::Foundation::PROPERTYKEY,
            value: *mut PROPVARIANT,
        ) -> HRESULT;
        fn set_property_value(
            &self,
            device_name: PCWSTR,
            b_fx_store: i32,
            key: *const windows::Win32::Foundation::PROPERTYKEY,
            value: *mut PROPVARIANT,
        ) -> HRESULT;
        fn set_default_endpoint(&self, device_name: PCWSTR, role: ERole) -> HRESULT;
        fn set_endpoint_visibility(&self, device_name: PCWSTR, visible: i32) -> HRESULT;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe fn device_id(dev: &IMMDevice) -> Option<String> {
        let pwstr: PWSTR = dev.GetId().ok()?;
        let id = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
        id
    }

    unsafe fn device_friendly_name(dev: &IMMDevice) -> Option<String> {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        if let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName) {
            let text = prop.to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
        if let Ok(prop) = store.GetValue(&PKEY_DeviceInterface_FriendlyName) {
            let text = prop.to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
        None
    }

    unsafe fn enum_flow_with_mask(
        enumerator: &IMMDeviceEnumerator,
        flow: EDataFlow,
        state_mask: u32,
    ) -> Vec<AudioEndpoint> {
        let default_id = enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|d| device_id(&d));

        let Ok(collection) = enumerator.EnumAudioEndpoints(flow, windows::Win32::Media::Audio::DEVICE_STATE(state_mask)) else {
            return Vec::new();
        };
        let count = collection.GetCount().unwrap_or(0);
        let mut out = Vec::with_capacity(count as usize);

        for i in 0..count {
            if let Ok(dev) = collection.Item(i) {
                if let (Some(id), Some(name)) = (device_id(&dev), device_friendly_name(&dev)) {
                    let is_default = default_id.as_deref() == Some(id.as_str());
                    let is_virtual_cable = is_vbcable_name(&name);
                    out.push(AudioEndpoint {
                        id,
                        name,
                        is_default,
                        is_virtual_cable,
                    });
                }
            }
        }
        out
    }

    pub fn inspect_audio_environment() -> AudioEnvironment {
        unsafe {
            let _com = ComApartment::enter();
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return AudioEnvironment::default();
            };

            let capture_devices = enum_flow_with_mask(&enumerator, eCapture, DEVICE_STATE_ACTIVE.0);
            let render_devices = enum_flow_with_mask(&enumerator, eRender, DEVICE_STATE_ACTIVE.0);
            // Include disabled render endpoints when locating VB-CABLE internal channel,
            // because it is auto-hidden while voice changer is idle.
            let all_render = enum_flow_with_mask(
                &enumerator,
                eRender,
                DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0,
            );

            let vbcable_render = all_render
                .iter()
                .find(|d| {
                    let low = d.name.to_lowercase();
                    !is_vbcable_16ch(&d.name)
                        && (low.contains("cable input") || low.contains("easy-rvc"))
                })
                .or_else(|| {
                    all_render
                        .iter()
                        .find(|d| d.is_virtual_cable && !is_vbcable_16ch(&d.name))
                })
                .cloned();
            let vbcable_capture = capture_devices
                .iter()
                .find(|d| {
                    let low = d.name.to_lowercase();
                    !is_vbcable_16ch(&d.name)
                        && (low.contains("cable output") || low.contains("easy-rvc"))
                })
                .or_else(|| {
                    capture_devices
                        .iter()
                        .find(|d| d.is_virtual_cable && !is_vbcable_16ch(&d.name))
                })
                .cloned();

            AudioEnvironment {
                capture_devices,
                render_devices,
                vbcable_render,
                vbcable_capture,
            }
        }
    }

    /// Dynamically shows (enables) or hides (disables) the VB-CABLE internal render channel
    /// (`Easy-RVC 内部通道-勿选`), while protecting the user's real speakers/headphones from being displaced.
    pub fn set_vbcable_render_visible(visible: bool) -> Result<(), String> {
        let env = inspect_audio_environment();
        let Some(vb_render) = env.vbcable_render.clone() else {
            return Ok(());
        };
        unsafe {
            let _com = ComApartment::enter();
            let (enumerator, policy) = audio_interfaces()?;
            let previous = role_defaults(&enumerator, eRender)?;
            if !visible && previous.iter().any(|id| id.as_deref() == Some(vb_render.id.as_str())) {
                return Ok(());
            }

            let wide = to_wide(&vb_render.id);
            let hr = policy.set_endpoint_visibility(PCWSTR(wide.as_ptr()), if visible { 1 } else { 0 });
            if hr.is_err() {
                return Err(format!("切换内部通道显隐失败 ({:?})", hr));
            }
            if visible {
                // Wait for Audiosrv to publish the newly enabled endpoint.
                std::thread::sleep(std::time::Duration::from_millis(320));
                let current = role_defaults(&enumerator, eRender)?;
                restore_roles(&policy, &previous, &current, &vb_render.id)?;
            }
            Ok(())
        }
    }

    unsafe fn audio_interfaces() -> Result<(IMMDeviceEnumerator, IPolicyConfig), String> {
        let enumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .map_err(|e| format!("无法枚举 Windows 音频设备：{e}"))?;
        let policy = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            .map_err(|e| format!("无法初始化 Windows 音频切换接口：{e}"))?;
        Ok((enumerator, policy))
    }

    unsafe fn role_defaults(
        enumerator: &IMMDeviceEnumerator,
        flow: EDataFlow,
    ) -> Result<RoleDefaults, String> {
        let mut defaults: RoleDefaults = Default::default();
        for (index, role) in ROLES.into_iter().enumerate() {
            match enumerator.GetDefaultAudioEndpoint(flow, role) {
                Ok(endpoint) => {
                    defaults[index] = Some(device_id(&endpoint).ok_or("无法读取默认音频设备 ID")?);
                }
                // HRESULT_FROM_WIN32(ERROR_NOT_FOUND): no default for this role.
                Err(error) if error.code() == HRESULT(0x80070490u32 as i32) => {}
                Err(error) => return Err(format!("无法读取 Windows 默认音频设备：{error}")),
            }
        }
        Ok(defaults)
    }

    unsafe fn set_role(policy: &IPolicyConfig, index: usize, device_id: &str) -> Result<(), String> {
        let wide = to_wide(device_id);
        policy.set_default_endpoint(PCWSTR(wide.as_ptr()), ROLES[index])
            .ok().map_err(|error| format!("切换系统默认音频设备失败：{error}"))
    }

    unsafe fn restore_roles(
        policy: &IPolicyConfig,
        previous: &RoleDefaults,
        current: &RoleDefaults,
        cable_id: &str,
    ) -> Result<(), String> {
        let mut result = Ok(());
        for (index, original) in defaults_to_restore(previous, current, cable_id) {
            if original != cable_id {
                if let Err(error) = set_role(policy, index, original) {
                    result = Err(error);
                }
            }
        }
        result
    }

    pub fn capture_recording_route(cable_id: String) -> Result<MicRouteBackup, String> {
        unsafe {
            let _com = ComApartment::enter();
            let (enumerator, _) = audio_interfaces()?;
            let previous = role_defaults(&enumerator, eCapture)?;
            Ok(MicRouteBackup { cable_id, previous })
        }
    }

    pub fn apply_recording_route(backup: &MicRouteBackup) -> Result<(), String> {
        unsafe {
            let _com = ComApartment::enter();
            let (enumerator, policy) = audio_interfaces()?;
            let current = role_defaults(&enumerator, eCapture)?;
            for (index, original) in backup.previous.iter().enumerate() {
                if original.is_some() && current[index] == *original
                    && original.as_deref() != Some(backup.cable_id.as_str())
                {
                    set_role(&policy, index, &backup.cable_id)?;
                }
            }
            Ok(())
        }
    }

    pub fn restore_recording_route(backup: &MicRouteBackup) -> Result<(), String> {
        unsafe {
            let _com = ComApartment::enter();
            let (enumerator, policy) = audio_interfaces()?;
            let current = role_defaults(&enumerator, eCapture)?;
            restore_roles(&policy, &backup.previous, &current, &backup.cable_id)
        }
    }

    pub fn hide_window(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let _ = ShowWindow(HWND(hwnd_raw as *mut core::ffi::c_void), SW_HIDE);
        }
    }

    pub fn show_window(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// Installs bundled VB-CABLE silently with UAC elevation, or downloads official package first.
    pub fn launch_vbcable_installer() -> Result<String, String> {
        let bundled = crate::config::candidate_app_roots()
            .into_iter()
            .map(|root| root.join("drivers").join("VBCABLE_Setup_x64.exe"))
            .find(|p| p.is_file());

        if let Some(bundled) = bundled {
            run_elevated(&bundled, "-i -h")?;
            return Ok("已调起内置 VB-CABLE 静默安装程序，请在 UAC 弹窗中确认并等待几秒后刷新状态。".into());
        }

        // Download official VB-CABLE pack into %TEMP%\EasyRVC-VBCABLE and launch silent install
        let temp_dir = std::env::temp_dir().join("EasyRVC-VBCABLE");
        let _ = std::fs::create_dir_all(&temp_dir);
        let setup_exe = temp_dir.join("VBCABLE_Setup_x64.exe");

        if !setup_exe.is_file() {
            let ps_script = format!(
                "$zip = '{}'; $out = '{}'; Invoke-WebRequest -Uri 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip' -OutFile $zip; Expand-Archive -Path $zip -DestinationPath $out -Force",
                temp_dir.join("vbcable.zip").display(),
                temp_dir.display()
            );
            let status = std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_script])
                .status()
                .map_err(|e| format!("无法下载 VB-CABLE 官方安装包: {e}"))?;
            if !status.success() || !setup_exe.is_file() {
                // Fallback: open official download page in browser
                let _ = open_url("https://vb-audio.com/Cable/");
                return Err("自动下载失败，已为你打开 VB-CABLE 官网，请手动下载安装后点击刷新。".into());
            }
        }

        run_elevated(&setup_exe, "-i -h")?;
        Ok("已下载并调起 VB-CABLE 静默安装程序，确认 UAC 授权后稍等几秒点击刷新即可。".into())
    }

    fn run_elevated(exe: &PathBuf, args: &str) -> Result<(), String> {
        let verb = to_wide("runas");
        let file = to_wide(&exe.to_string_lossy());
        let params = to_wide(args);
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR(params.as_ptr()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err("调起管理员权限安装被取消或失败。".into());
        }
        Ok(())
    }

    fn shell_open_detached(target: String, ensure_dir: bool) {
        std::thread::spawn(move || {
            if ensure_dir {
                let _ = std::fs::create_dir_all(&target);
            }
            unsafe {
                let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let verb = to_wide("open");
                let wide_target = to_wide(&target);
                ShellExecuteW(
                    None,
                    PCWSTR(verb.as_ptr()),
                    PCWSTR(wide_target.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
                if com_hr.is_ok() {
                    CoUninitialize();
                }
            }
        });
    }

    pub fn open_url(url: &str) -> Result<(), String> {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        {
            return Err("无效的外部链接地址".into());
        }
        shell_open_detached(trimmed.to_string(), false);
        Ok(())
    }

    #[repr(C)]
    struct RawPropVariantLpwstr {
        vt: u16, // VT_LPWSTR = 31
        r1: u16,
        r2: u16,
        r3: u16,
        pwsz_val: *mut u16,
        _pad: usize,
    }

    unsafe fn set_device_desc_lpwstr(
        policy: &IPolicyConfig,
        pcw: PCWSTR,
        new_name: &str,
    ) -> HRESULT {
        let mut wide = to_wide(new_name);
        let mut raw = RawPropVariantLpwstr {
            vt: 31, // VT_LPWSTR
            r1: 0,
            r2: 0,
            r3: 0,
            pwsz_val: wide.as_mut_ptr(),
            _pad: 0,
        };
        policy.set_property_value(
            pcw,
            0,
            &PKEY_Device_DeviceDesc,
            (&mut raw as *mut RawPropVariantLpwstr).cast::<PROPVARIANT>(),
        )
    }

    /// Hides confusing `CABLE In 16ch` and renames `CABLE Input` / `CABLE Output` via
    /// `IPolicyConfig::SetPropertyValue` (delegates directly to Windows Audio Service `Audiosrv`).
    pub fn apply_vbcable_friendly_names() -> Result<(usize, usize), (bool, String)> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| (false, format!("无法初始化音频枚举器: {e}")))?;
            let policy: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                    .map_err(|e| (false, format!("无法初始化 IPolicyConfig: {e}")))?;

            let mut hidden_count = 0usize;
            let mut renamed_count = 0usize;
            let mut need_admin = false;
            let mut last_err: Option<String> = None;

            // Process Render endpoints (hide 16ch, rename main CABLE Input)
            if let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                let count = collection.GetCount().unwrap_or(0);
                for i in 0..count {
                    if let Ok(dev) = collection.Item(i) {
                        let (Some(id), Some(name)) = (device_id(&dev), device_friendly_name(&dev))
                        else {
                            continue;
                        };
                        let wide = to_wide(&id);
                        let pcw = PCWSTR(wide.as_ptr());

                        if is_vbcable_16ch(&name) {
                            let hr = policy.set_endpoint_visibility(pcw, 0);
                            if hr.is_ok() {
                                hidden_count += 1;
                            } else if hr.0 == 0x80070005u32 as i32 {
                                need_admin = true;
                            } else {
                                last_err = Some(format!("隐藏 16ch 失败 ({:?})", hr));
                            }
                        } else if is_vbcable_name(&name) {
                            let hr = set_device_desc_lpwstr(&policy, pcw, "Easy-RVC 内部通道-勿选");
                            if hr.is_ok() {
                                renamed_count += 1;
                            } else if hr.0 == 0x80070005u32 as i32 {
                                need_admin = true;
                            } else {
                                last_err = Some(format!("重命名 CABLE Input 失败 ({:?})", hr));
                            }
                        }
                    }
                }
            }

            // Process Capture endpoints (rename CABLE Output -> Easy-RVC 虚拟麦克风)
            if let Ok(collection) = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
                let count = collection.GetCount().unwrap_or(0);
                for i in 0..count {
                    if let Ok(dev) = collection.Item(i) {
                        let (Some(id), Some(name)) = (device_id(&dev), device_friendly_name(&dev))
                        else {
                            continue;
                        };
                        let wide = to_wide(&id);
                        let pcw = PCWSTR(wide.as_ptr());

                        if is_vbcable_16ch(&name) {
                            let hr = policy.set_endpoint_visibility(pcw, 0);
                            if hr.is_ok() {
                                hidden_count += 1;
                            } else if hr.0 == 0x80070005u32 as i32 {
                                need_admin = true;
                            }
                        } else if is_vbcable_name(&name) {
                            let hr = set_device_desc_lpwstr(&policy, pcw, "Easy-RVC 虚拟麦克风");
                            if hr.is_ok() {
                                renamed_count += 1;
                            } else if hr.0 == 0x80070005u32 as i32 {
                                need_admin = true;
                            } else {
                                last_err = Some(format!("重命名 CABLE Output 失败 ({:?})", hr));
                            }
                        }
                    }
                }
            }

            if need_admin {
                return Err((true, "需要管理员权限修改系统音频设备属性".into()));
            }
            if renamed_count == 0 && hidden_count == 0 {
                if let Some(err) = last_err {
                    return Err((false, err));
                }
            }
            Ok((renamed_count, hidden_count))
        }
    }

    pub fn apply_vbcable_friendly_names_elevated() -> Result<(), String> {
        apply_vbcable_friendly_names()
            .map(|_| ())
            .map_err(|(_, msg)| msg)
    }

    /// Tries in-process via Audiosrv first (zero UAC if allowed); falls back to elevated helper if E_ACCESSDENIED.
    pub fn launch_vbcable_organizer() -> Result<String, String> {
        match apply_vbcable_friendly_names() {
            Ok((renamed, hidden)) => Ok(format!(
                "整理完成：已重命名 {} 个虚拟设备，隐藏 {} 个多余 16ch 设备！",
                renamed, hidden
            )),
            Err((true, _)) => {
                let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {e}"))?;
                run_elevated(&exe, "--optimize-vbcable")?;
                Ok("已通过管理员权限整理虚拟声卡（隐藏 16ch 并改名为 Easy-RVC 虚拟麦克风），稍等 1 秒点「刷新」即可。".into())
            }
            Err((false, msg)) => Err(msg),
        }
    }

    pub fn open_folder(path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return;
        }
        shell_open_detached(trimmed.to_string(), true);
    }
}

#[cfg(windows)]
pub use win_impl::{
    apply_recording_route, apply_vbcable_friendly_names_elevated, capture_recording_route,
    hide_window, inspect_audio_environment,
    launch_vbcable_installer, launch_vbcable_organizer, open_folder, open_url,
    restore_recording_route, set_vbcable_render_visible, show_window,
};

#[cfg(not(windows))]
pub fn apply_vbcable_friendly_names_elevated() -> Result<(), String> {
    Ok(())
}
#[cfg(not(windows))]
pub fn launch_vbcable_organizer() -> Result<String, String> {
    Err("仅支持 Windows".into())
}
#[cfg(not(windows))]
pub fn set_vbcable_render_visible(_visible: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn inspect_audio_environment() -> AudioEnvironment {
    AudioEnvironment::default()
}
#[cfg(not(windows))]
pub fn capture_recording_route(_cable_id: String) -> Result<MicRouteBackup, String> {
    Err("仅支持 Windows".into())
}
#[cfg(not(windows))]
pub fn apply_recording_route(_backup: &MicRouteBackup) -> Result<(), String> { Ok(()) }
#[cfg(not(windows))]
pub fn restore_recording_route(_backup: &MicRouteBackup) -> Result<(), String> { Ok(()) }
#[cfg(not(windows))]
pub fn hide_window(_hwnd_raw: isize) {}
#[cfg(not(windows))]
pub fn show_window(_hwnd_raw: isize) {}
#[cfg(not(windows))]
pub fn open_folder(_path: &str) {}
#[cfg(not(windows))]
pub fn launch_vbcable_installer() -> Result<String, String> {
    Err("VB-CABLE 仅支持 Windows".into())
}
#[cfg(not(windows))]
pub fn open_url(_url: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restoration_keeps_roles_the_user_changed() {
        let previous = [Some("desktop".into()), Some("media".into()), Some("headset".into())];
        let current = [Some("cable".into()), Some("external-speaker".into()), Some("cable".into())];
        let restored: Vec<_> = defaults_to_restore(&previous, &current, "cable").collect();
        assert_eq!(restored, [(0, "desktop"), (2, "headset")]);
    }
}
