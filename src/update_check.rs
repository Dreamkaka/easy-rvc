//! Non-intrusive background GitHub Release update checker using native Windows WinHTTP.
//! Never blocks startup, silently ignores offline/network errors, and respects system proxies.

use std::sync::{Arc, Mutex};
use std::time::Duration;

const GITHUB_API_HOST: &str = "api.github.com";
const GITHUB_LATEST_PATH: &str = "/repos/lumia1998/easy-rvc/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseUpdate {
    pub version: String,
    pub url: String,
}

pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Spawns a quiet background thread to check GitHub Releases once after a short delay.
pub fn spawn_update_check(current_version: &'static str) -> Arc<Mutex<Option<ReleaseUpdate>>> {
    let slot = Arc::new(Mutex::new(None));
    let slot_bg = Arc::clone(&slot);
    std::thread::Builder::new()
        .name("easy-rvc-update-check".into())
        .spawn(move || {
            // Delay slightly so app startup, GPU probe, and audio init have full priority.
            std::thread::sleep(Duration::from_secs(3));
            if let Some(update) = fetch_latest_release(current_version) {
                if let Ok(mut guard) = slot_bg.lock() {
                    *guard = Some(update);
                }
            }
        })
        .ok();
    slot
}

#[cfg(windows)]
fn fetch_latest_release(current_version: &str) -> Option<ReleaseUpdate> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WinHttpCloseHandle,
        WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };
    use windows::core::PCWSTR;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain([0]).collect()
    }

    struct HandleGuard(*mut core::ffi::c_void);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let body = unsafe {
        let ua = wide(&format!("Easy-RVC/{current_version}"));
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _session_guard = HandleGuard(session);
        let _ = WinHttpSetTimeouts(session, 4000, 4000, 4000, 5000);

        let host = wide(GITHUB_API_HOST);
        let connect = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
        if connect.is_null() {
            return None;
        }
        let _connect_guard = HandleGuard(connect);

        let verb = wide("GET");
        let path = wide(GITHUB_LATEST_PATH);
        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return None;
        }
        let _req_guard = HandleGuard(request);

        let headers = wide("Accept: application/vnd.github+json\r\n");
        if WinHttpSendRequest(
            request,
            Some(&headers[..headers.len() - 1]),
            None,
            0,
            0,
            0,
        )
        .is_err()
        {
            return None;
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()).is_err() {
            return None;
        }

        let mut buf: Vec<u8> = Vec::with_capacity(4096);
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail).is_err() || avail == 0 {
                break;
            }
            if buf.len() + (avail as usize) > 256 * 1024 {
                break;
            }
            let start = buf.len();
            buf.resize(start + avail as usize, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(
                request,
                buf[start..].as_mut_ptr() as *mut core::ffi::c_void,
                avail,
                &mut read,
            )
            .is_err()
            {
                return None;
            }
            buf.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        String::from_utf8(buf).ok()?
    };

    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    let tag = json.get("tag_name")?.as_str()?.trim();
    if !is_newer_version(tag, current_version) {
        return None;
    }
    let url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or("https://github.com/lumia1998/easy-rvc/releases")
        .to_string();
    Some(ReleaseUpdate {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        url,
    })
}

#[cfg(not(windows))]
fn fetch_latest_release(_current_version: &str) -> Option<ReleaseUpdate> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_tags_and_prereleases() {
        assert_eq!(parse_semver("v0.1.7"), Some((0, 1, 7)));
        assert_eq!(parse_semver("0.2.0-beta.1"), Some((0, 2, 0)));
        assert!(is_newer_version("v0.1.7", "0.1.6"));
        assert!(is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("v0.1.6", "0.1.6"));
        assert!(!is_newer_version("v0.1.5", "0.1.6"));
    }
}
