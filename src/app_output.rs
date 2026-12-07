//! Per-application render endpoint preferences used by the Windows volume mixer.
//! The contract is private. Query known interface IDs and leave routing unchanged if unavailable.

use super::{windows_capture::process_path, AppOutputBackup};
use std::ffi::c_void;
use std::path::Path;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::WinRT::{
    RoGetActivationFactory, RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED,
};
use windows_core::{IInspectable_Vtbl, Interface, HRESULT, HSTRING};

const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

windows_core::imp::define_interface!(
    AudioPolicy,
    AudioPolicyVtbl,
    0xab3d4648_e242_459f_b02f_541c70306324
);
windows_core::imp::define_interface!(
    LegacyAudioPolicy,
    AudioPolicyVtbl,
    0x2a59116d_6c4f_45e0_a74f_707e3fef9258
);

#[repr(C)]
pub struct AudioPolicyVtbl {
    base: IInspectable_Vtbl,
    // Event and volume-context methods preceding the two endpoint methods on both versions.
    reserved: [usize; 19],
    set_endpoint:
        unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut c_void) -> HRESULT,
    get_endpoint:
        unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut HSTRING) -> HRESULT,
}

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        Self(unsafe { RoInitialize(RO_INIT_SINGLETHREADED).is_ok() })
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() };
        }
    }
}

enum Policy {
    Current(AudioPolicy),
    Legacy(LegacyAudioPolicy),
}

impl Policy {
    fn new() -> Result<Self, String> {
        let class = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        unsafe {
            RoGetActivationFactory(&class)
                .map(Self::Current)
                .or_else(|_| RoGetActivationFactory(&class).map(Self::Legacy))
                .map_err(|err| format!("Windows 无法切换应用的播放设备：{err}"))
        }
    }

    fn interface(&self) -> (&AudioPolicyVtbl, *mut c_void) {
        match self {
            Self::Current(policy) => (policy.vtable(), policy.as_raw()),
            Self::Legacy(policy) => (policy.vtable(), policy.as_raw()),
        }
    }

    fn get(&self, pid: u32, role: ERole) -> Result<Option<String>, String> {
        let (vtable, raw) = self.interface();
        let mut endpoint = HSTRING::new();
        let status = unsafe { (vtable.get_endpoint)(raw, pid, eRender, role, &mut endpoint) };
        // Windows reports no override either as an empty HSTRING or as ERROR_NOT_FOUND.
        if matches!(status.0 as u32, 0x80070490 | 0x80070002) {
            return Ok(None);
        }
        status
            .ok()
            .map_err(|err| format!("无法读取应用原来的播放设备：{err}"))?;
        Ok((!endpoint.is_empty()).then(|| endpoint.to_string_lossy()))
    }

    fn set(&self, pid: u32, role: ERole, endpoint: Option<&str>) -> Result<(), String> {
        let (vtable, raw) = self.interface();
        let id = endpoint.map_or_else(HSTRING::new, HSTRING::from);
        // WinRT passes HSTRING by its pointer-sized handle, as in RoGetActivationFactory.
        unsafe { (vtable.set_endpoint)(raw, pid, eRender, role, std::mem::transmute_copy(&id)) }
            .ok()
            .map_err(|err| format!("无法切换应用的播放设备：{err}"))
    }
}

pub fn capture_output_route(pid: u32, endpoint_id: &str) -> Result<AppOutputBackup, String> {
    let executable = process_path(pid).map_err(|err| format!("无法读取应用进程：{err}"))?;
    let _apartment = Apartment::enter();
    let policy = Policy::new()?;
    let mut previous = [None, None, None];
    for (slot, role) in previous.iter_mut().zip(ROLES) {
        *slot = policy.get(pid, role)?;
    }
    let device = super::format_render_device_id(endpoint_id);
    Ok(AppOutputBackup {
        pid,
        executable,
        device,
        previous,
    })
}

pub fn apply_output_route(backup: &AppOutputBackup) -> Result<(), String> {
    if !matches_executable(backup.pid, &backup.executable) {
        return Err("应用已退出，请刷新应用列表后重新选择。".into());
    }
    let _apartment = Apartment::enter();
    let policy = Policy::new()?;
    let mut pre_call: [Option<String>; 3] = [None, None, None];
    for (slot, role) in pre_call.iter_mut().zip(ROLES) {
        *slot = policy.get(backup.pid, role)?;
    }
    let mut applied_count = 0usize;
    for role in ROLES {
        if let Err(err) = policy.set(backup.pid, role, Some(&backup.device)) {
            let mut rollback_err: Option<String> = None;
            for rollback_idx in 0..applied_count {
                let rollback_role = ROLES[rollback_idx];
                match policy.get(backup.pid, rollback_role) {
                    Ok(current)
                        if current
                            .as_deref()
                            .is_some_and(|d| d.eq_ignore_ascii_case(&backup.device)) =>
                    {
                        if let Err(rb_err) = policy.set(
                            backup.pid,
                            rollback_role,
                            pre_call[rollback_idx].as_deref(),
                        ) {
                            rollback_err = Some(rb_err);
                        }
                    }
                    Ok(_) => {}
                    Err(rb_err) => {
                        rollback_err = Some(rb_err);
                    }
                }
            }
            return match rollback_err {
                Some(rb_err) => Err(format!("{err}。回滚部分已修改的音频角色失败：{rb_err}")),
                None => Err(err),
            };
        }
        applied_count += 1;
    }
    Ok(())
}

pub fn reapply_output_route(backup: &AppOutputBackup) -> Result<(), String> {
    apply_output_route(backup)
}

pub fn is_routed_to(pid: u32, endpoint_id: &str) -> Result<bool, String> {
    if !super::is_process_alive(pid) {
        return Ok(false);
    }
    let expected = super::format_render_device_id(endpoint_id);
    let _apartment = Apartment::enter();
    let policy = Policy::new()?;
    for role in ROLES {
        let current = policy.get(pid, role)?;
        if !current
            .as_deref()
            .is_some_and(|device| device.eq_ignore_ascii_case(&expected))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn matches_executable(pid: u32, executable: &str) -> bool {
    super::is_process_alive(pid)
        && process_path(pid).is_ok_and(|path| path.eq_ignore_ascii_case(executable))
}

fn replacement_pid(executable: &str) -> Option<u32> {
    let name = Path::new(executable).file_name()?.to_str()?;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(snapshot, &mut entry);
        let mut pid = None;
        while next.is_ok() {
            let end = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name)
                && matches_executable(entry.th32ProcessID, executable)
            {
                pid = Some(entry.th32ProcessID);
                break;
            }
            next = Process32NextW(snapshot, &mut entry);
        }
        let _ = CloseHandle(snapshot);
        pid
    }
}

pub fn restore_output_route(backup: &AppOutputBackup) -> Result<(), String> {
    let pid = if matches_executable(backup.pid, &backup.executable) {
        backup.pid
    } else {
        replacement_pid(&backup.executable)
            .ok_or("原应用已退出。重新打开该应用后，可在音效板刷新应用列表以恢复原播放设备。")?
    };
    let _apartment = Apartment::enter();
    let policy = Policy::new()?;
    for (role, previous) in ROLES.into_iter().zip(&backup.previous) {
        let current = policy.get(pid, role)?;
        if current
            .as_deref()
            .is_some_and(|device| device.eq_ignore_ascii_case(&backup.device))
        {
            policy.set(pid, role, previous.as_deref())?;
        }
    }
    Ok(())
}
