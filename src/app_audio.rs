use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioApp {
    pub pid: u32,
    pub name: String,
    pub detail: Option<String>,
    pub playing: bool,
    pub output_ids: Vec<String>,
    pub audible_output_ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppOutputBackup {
    pid: u32,
    executable: String,
    device: String,
    previous: [Option<String>; 3],
}

#[cfg(windows)]
#[path = "app_output.rs"]
mod app_output;

#[cfg(windows)]
pub use app_output::{apply_output_route, capture_output_route, restore_output_route};

#[cfg(not(windows))]
pub fn capture_output_route(_: u32, _: &str) -> Result<AppOutputBackup, String> {
    Err("Application output routing is supported on Windows only".into())
}

#[cfg(not(windows))]
pub fn apply_output_route(_: &AppOutputBackup) -> Result<(), String> {
    Err("Application output routing is supported on Windows only".into())
}

#[cfg(not(windows))]
pub fn restore_output_route(_: &AppOutputBackup) -> Result<(), String> {
    Err("Application output routing is supported on Windows only".into())
}

#[cfg(windows)]
mod windows_capture {
    use super::AudioApp;
    use std::collections::{BTreeMap, HashMap};
    use std::io::{self, Write};
    use std::mem::{size_of, ManuallyDrop};
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible,
    };
    use windows_core::BOOL;
    use windows::Win32::Media::Audio::{
        eRender, ActivateAudioInterfaceAsync, AudioSessionStateExpired,
        IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
        IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
        IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
        AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, DEVICE_STATE_ACTIVE,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        WAVEFORMATEX, WAVE_FORMAT_PCM,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IAgileObject, IAgileObject_Impl, BLOB,
        CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, OpenProcess, QueryFullProcessImageNameW, WaitForMultipleObjects,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };
    use windows::Win32::System::Variant::VT_BLOB;
    use windows_core::{implement, Interface, Ref, HRESULT, PCWSTR, PWSTR};

    struct ComApartment(bool);

    impl ComApartment {
        fn enter() -> Self {
            Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() })
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    fn visible_window_titles() -> HashMap<u32, String> {
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return BOOL(1);
            }
            let mut pid = 0_u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return BOOL(1);
            }
            let titles = &mut *(lparam.0 as *mut HashMap<u32, String>);
            if titles.contains_key(&pid) {
                return BOOL(1);
            }
            let mut buf = vec![0_u16; (len as usize) + 1];
            let read = GetWindowTextW(hwnd, &mut buf);
            if read > 0 {
                let title = String::from_utf16_lossy(&buf[..read as usize]).trim().to_owned();
                if !title.is_empty() {
                    titles.insert(pid, title);
                }
            }
            BOOL(1)
        }

        let mut titles = HashMap::new();
        let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM((&mut titles as *mut HashMap<u32, String>) as isize)) };
        titles
    }

    fn clean_window_detail(app_name: &str, raw_title: &str) -> Option<String> {
        let trimmed = raw_title.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(app_name) {
            return None;
        }
        let suffix = format!(" - {app_name}");
        let cleaned = trimmed.strip_suffix(&suffix).unwrap_or(trimmed).trim();
        if cleaned.is_empty() || cleaned.eq_ignore_ascii_case(app_name) {
            None
        } else {
            Some(cleaned.to_owned())
        }
    }

    pub(super) fn process_path(pid: u32) -> windows_core::Result<String> {
        let handle = Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)? });
        let mut path = vec![0_u16; 32768];
        let mut length = path.len() as u32;
        unsafe {
            QueryFullProcessImageNameW(handle.0, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length)?;
        }
        Ok(String::from_utf16_lossy(&path[..length as usize]))
    }

    fn friendly_process_name(path: &str) -> String {
        let name = Path::new(path).file_stem().and_then(|name| name.to_str()).unwrap_or(path);
        match name.to_ascii_lowercase().as_str() {
            "cloudmusic" => "网易云音乐".into(),
            "qqmusic" => "QQ 音乐".into(),
            "kugou" | "kugoumusic" => "酷狗音乐".into(),
            "kwmusic" => "酷我音乐".into(),
            "lx-music-desktop" => "洛雪音乐".into(),
            "yesplaymusic" => "YesPlayMusic".into(),
            "hyplayer" => "HyPlayer".into(),
            "applemusic" => "Apple Music".into(),
            "spotify" => "Spotify".into(),
            "foobar2000" => "foobar2000".into(),
            "musicbee" => "MusicBee".into(),
            "potplayermini64" | "potplayermini" => "PotPlayer".into(),
            "vlc" => "VLC".into(),
            "bilibili" => "哔哩哔哩".into(),
            "douyin" => "抖音".into(),
            "centbrowser" => "Cent Browser".into(),
            "chrome" => "Google Chrome".into(),
            "msedge" => "Microsoft Edge".into(),
            "firefox" => "Firefox".into(),
            "brave" => "Brave".into(),
            "vivaldi" => "Vivaldi".into(),
            "opera" => "Opera".into(),
            "arc" => "Arc".into(),
            "steam" | "steamwebhelper" => "Steam".into(),
            "wallpaper64" | "wallpaper32" => "Wallpaper Engine".into(),
            "wechat" | "weixin" => "微信".into(),
            "qq" => "QQ".into(),
            "discord" => "Discord".into(),
            "telegram" => "Telegram".into(),
            "obs64" => "OBS Studio".into(),
            _ => name.to_owned(),
        }
    }

    pub fn audio_apps(engine_pid: Option<u32>) -> windows_core::Result<Vec<AudioApp>> {
        let _com = ComApartment::enter();
        let window_titles = visible_window_titles();
        let mut apps = BTreeMap::<u32, AudioApp>::new();
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for index in 0..devices.GetCount()? {
                let Ok(device) = devices.Item(index) else { continue };
                let Ok(raw_id) = device.GetId() else { continue };
                let id = raw_id.to_string();
                CoTaskMemFree(Some(raw_id.0.cast()));
                let Ok(id) = id else { continue };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
                for index in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(session) = sessions.GetSession(index) else { continue };
                    if session.GetState().ok() == Some(AudioSessionStateExpired) {
                        continue;
                    }
                    let Ok(control) = session.cast::<IAudioSessionControl2>() else { continue };
                    let Ok(pid) = control.GetProcessId() else { continue };
                    if pid == 0 || pid == std::process::id() || Some(pid) == engine_pid {
                        continue;
                    }
                    let playing = session.cast::<IAudioMeterInformation>().ok()
                        .and_then(|meter| meter.GetPeakValue().ok())
                        .is_some_and(|peak| peak > 0.0001);
                    if let Some(app) = apps.get_mut(&pid) {
                        app.playing |= playing;
                        if playing && !app.audible_output_ids.contains(&id) {
                            app.audible_output_ids.push(id.clone());
                        }
                        if !app.output_ids.contains(&id) {
                            app.output_ids.push(id.clone());
                        }
                    } else if let Ok(path) = process_path(pid) {
                        let name = friendly_process_name(&path);
                        let detail = window_titles
                            .get(&pid)
                            .and_then(|title| clean_window_detail(&name, title));
                        apps.insert(pid, AudioApp {
                            pid, name, detail, playing,
                            output_ids: vec![id.clone()],
                            audible_output_ids: if playing { vec![id.clone()] } else { Vec::new() },
                        });
                    }
                }
            }
        }
        let mut apps: Vec<_> = apps.into_values().collect();
        apps.sort_by(|a, b| b.playing.cmp(&a.playing).then(a.name.cmp(&b.name)).then(a.pid.cmp(&b.pid)));
        Ok(apps)
    }

    #[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
    struct Completion(mpsc::Sender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Completion_Impl {
        fn ActivateCompleted(&self, _: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> windows_core::Result<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    impl IAgileObject_Impl for Completion_Impl {}

    unsafe fn activate(pid: u32) -> Result<IAudioClient, Box<dyn std::error::Error>> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let properties = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                            pBlobData: std::ptr::from_mut(&mut params).cast(),
                        },
                    },
                    ..Default::default()
                }),
            },
        });
        let (done, ready) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Completion(done).into();
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*properties),
            &handler,
        )?;
        ready.recv_timeout(Duration::from_secs(5))?;
        let mut status = HRESULT(0);
        let mut interface = None;
        operation.GetActivateResult(&mut status, &mut interface)?;
        status.ok()?;
        Ok(interface.ok_or("Windows did not return an audio client")?.cast()?)
    }

    pub fn capture(pid: u32, parent_pid: u32) -> Result<(), Box<dyn std::error::Error>> {
        if pid == 0 || pid == parent_pid || pid == std::process::id() {
            return Err("Invalid audio source process".into());
        }
        let _com = ComApartment::enter();
        unsafe {
            let target = Handle(OpenProcess(PROCESS_SYNCHRONIZE, false, pid)?);
            let parent = Handle(OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid)?);
            let ready = Handle(CreateEventW(None, false, false, PCWSTR::null())?);
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 2,
                nSamplesPerSec: 48_000,
                nAvgBytesPerSec: 192_000,
                nBlockAlign: 4,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let client = activate(pid)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                0,
                0,
                &format,
                None,
            )?;
            client.SetEventHandle(ready.0)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            let mut output = io::stdout().lock();
            output.write_all(b"ERVCPCM1")?;
            output.flush()?;
            let mut packet = Vec::new();
            loop {
                let event = WaitForMultipleObjects(&[parent.0, target.0, ready.0], false, 1000);
                if event == WAIT_OBJECT_0 || event.0 == WAIT_OBJECT_0.0 + 1 {
                    break;
                }
                if event == WAIT_TIMEOUT {
                    continue;
                }
                if event.0 != WAIT_OBJECT_0.0 + 2 {
                    return Err(windows_core::Error::from_win32().into());
                }
                while capture.GetNextPacketSize()? != 0 {
                    let mut data = std::ptr::null_mut();
                    let mut frames = 0;
                    let mut flags = 0;
                    capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let size = frames as usize * 4;
                    packet.resize(size, 0);
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        packet.fill(0);
                    } else {
                        packet.copy_from_slice(std::slice::from_raw_parts(data, size));
                    }
                    capture.ReleaseBuffer(frames)?;
                    output.write_all(&packet)?;
                }
                output.flush()?;
            }
            client.Stop()?;
        }
        Ok(())
    }
}

pub fn audio_apps(engine_pid: Option<u32>) -> Result<Vec<AudioApp>, String> {
    #[cfg(windows)]
    return windows_capture::audio_apps(engine_pid).map_err(|error| error.to_string());
    #[cfg(not(windows))]
    {
        let _ = engine_pid;
        Err("应用音源仅支持 Windows".into())
    }
}

pub fn is_process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    return windows_capture::process_path(pid).is_ok();
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

pub fn capture(pid: u32, parent_pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    return windows_capture::capture(pid, parent_pid).map_err(|error| error.to_string());
    #[cfg(not(windows))]
    {
        let _ = (pid, parent_pid);
        Err("应用音源仅支持 Windows".into())
    }
}
