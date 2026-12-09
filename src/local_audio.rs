//! Native Windows local audio preview (Media Foundation + WASAPI) and
//! zero-dependency microphone level / loopback tester.
//!
//! Keeps "Speakers Only" Soundpad playback and "Test Microphone" working
//! immediately on first launch even before the Python/GPU runtime is installed.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub struct LocalSfxSnapshot {
    pub playing: bool,
    pub path: Option<String>,
    pub last_error: Option<String>,
    pub error_seq: u64,
}

pub struct LocalSfxPlayer {
    state: Arc<Mutex<LocalSfxSnapshot>>,
    generation: Arc<AtomicU64>,
    volume_bits: Arc<AtomicU32>,
}

impl LocalSfxPlayer {
    pub fn new(initial_volume: f32) -> Self {
        Self {
            state: Arc::new(Mutex::new(LocalSfxSnapshot::default())),
            generation: Arc::new(AtomicU64::new(0)),
            volume_bits: Arc::new(AtomicU32::new(initial_volume.clamp(0.0, 1.0).to_bits())),
        }
    }

    pub fn snapshot(&self) -> LocalSfxSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume_bits
            .store(volume.clamp(0.0, 2.5).to_bits(), Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut st) = self.state.lock() {
            st.playing = false;
            st.path = None;
        }
    }

    pub fn play(&self, path: String, speaker_device_id: Option<String>) {
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut st) = self.state.lock() {
            st.playing = true;
            st.path = Some(path.clone());
        }
        let state = Arc::clone(&self.state);
        let generation = Arc::clone(&self.generation);
        let volume_bits = Arc::clone(&self.volume_bits);

        std::thread::spawn(move || {
            let result = win_impl::play_file_locally(
                &path,
                speaker_device_id.as_deref(),
                gen,
                &generation,
                &volume_bits,
            );
            if let Ok(mut st) = state.lock() {
                if generation.load(Ordering::SeqCst) == gen {
                    st.playing = false;
                    st.path = None;
                    if let Err(err) = result {
                        st.last_error = Some(err);
                        st.error_seq += 1;
                    }
                }
            }
        });
    }
}

impl Drop for LocalSfxPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Debug, Clone)]
pub struct MicTestSnapshot {
    pub active: bool,
    pub device_id: Option<String>,
    pub rms_db: f32,
    pub error: Option<String>,
}

impl Default for MicTestSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            device_id: None,
            rms_db: -90.0,
            error: None,
        }
    }
}

pub struct LocalMicTester {
    state: Arc<Mutex<MicTestSnapshot>>,
    generation: Arc<AtomicU64>,
    loopback: Arc<AtomicBool>,
}

impl LocalMicTester {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MicTestSnapshot::default())),
            generation: Arc::new(AtomicU64::new(0)),
            loopback: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn snapshot(&self) -> MicTestSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn is_active(&self) -> bool {
        self.state.lock().map(|g| g.active).unwrap_or(false)
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut st) = self.state.lock() {
            st.active = false;
            st.device_id = None;
            st.rms_db = -90.0;
        }
    }

    pub fn start(&self, mic_device_id: String, speaker_device_id: Option<String>, loopback: bool) {
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.loopback.store(loopback, Ordering::Relaxed);
        if let Ok(mut st) = self.state.lock() {
            st.active = true;
            st.device_id = Some(mic_device_id.clone());
            st.rms_db = -90.0;
            st.error = None;
        }
        let state = Arc::clone(&self.state);
        let generation = Arc::clone(&self.generation);
        let loopback_flag = Arc::clone(&self.loopback);

        std::thread::spawn(move || {
            let result = win_impl::run_mic_test(
                &mic_device_id,
                speaker_device_id.as_deref(),
                gen,
                &generation,
                &loopback_flag,
                &state,
            );
            if let Ok(mut st) = state.lock() {
                if generation.load(Ordering::SeqCst) == gen {
                    st.active = false;
                    st.rms_db = -90.0;
                    if let Err(err) = result {
                        st.error = Some(err);
                    }
                }
            }
        });
    }
}

impl Drop for LocalMicTester {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn samples_rms_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -90.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    let rms = (sum_sq / samples.len() as f64).sqrt();
    if rms <= 1e-6 {
        -90.0
    } else {
        (20.0 * rms.log10() as f32).clamp(-90.0, 0.0)
    }
}

#[cfg(windows)]
mod win_impl {
    use super::{MicTestSnapshot, samples_rms_db};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use windows::Win32::Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        IAudioCaptureClient, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, WAVEFORMATEX, eCapture, eConsole, eRender,
    };
    use windows::Win32::Media::MediaFoundation::{
        IMFSourceReader, MFAudioFormat_Float, MFCreateMediaType, MFCreateSourceReaderFromURL,
        MFMediaType_Audio, MFShutdown, MFStartup, MF_MT_AUDIO_BITS_PER_SAMPLE,
        MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE,
        MF_MT_SUBTYPE, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
        MF_VERSION,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    };
    use windows_core::PCWSTR;

    const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;

    struct ComGuard(bool);
    impl ComGuard {
        fn enter() -> Self {
            Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() })
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct MfGuard(bool);
    impl MfGuard {
        fn enter() -> Result<Self, String> {
            unsafe {
                MFStartup(MF_VERSION, 0)
                    .map_err(|e| format!("初始化 Windows 音频解码器失败：{e}"))?;
            }
            Ok(Self(true))
        }
    }
    impl Drop for MfGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    let _ = MFShutdown();
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain([0]).collect()
    }

    unsafe fn open_device(
        enumerator: &IMMDeviceEnumerator,
        device_id: Option<&str>,
        flow: windows::Win32::Media::Audio::EDataFlow,
    ) -> Result<IMMDevice, String> {
        if let Some(id) = device_id {
            let wide = to_wide(id);
            if let Ok(dev) = enumerator.GetDevice(PCWSTR(wide.as_ptr())) {
                return Ok(dev);
            }
        }
        enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .map_err(|e| format!("找不到可用的 Windows 音频设备：{e}"))
    }

    pub fn play_file_locally(
        path: &str,
        speaker_device_id: Option<&str>,
        my_gen: u64,
        generation: &AtomicU64,
        volume_bits: &AtomicU32,
    ) -> Result<(), String> {
        unsafe {
            let _com = ComGuard::enter();
            let _mf = MfGuard::enter()?;

            let wide_path = to_wide(path);
            let reader: IMFSourceReader =
                MFCreateSourceReaderFromURL(PCWSTR(wide_path.as_ptr()), None).map_err(|e| {
                    format!(
                        "无法解码音频文件（Windows 系统可能缺少该格式解码器）：{e}"
                    )
                })?;

            let stream_idx = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
            let partial_type = MFCreateMediaType()
                .map_err(|e| format!("创建音频格式描述失败：{e}"))?;
            partial_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| format!("设置音频主格式失败：{e}"))?;
            partial_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)
                .map_err(|e| format!("设置浮点 PCM 解码格式失败：{e}"))?;
            partial_type
                .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)
                .map_err(|e| format!("设置采样位深失败：{e}"))?;
            reader
                .SetCurrentMediaType(stream_idx, None, &partial_type)
                .map_err(|e| {
                    format!(
                        "无法将该音频文件转换为可播放格式：{e}"
                    )
                })?;

            let actual_type = reader
                .GetCurrentMediaType(stream_idx)
                .map_err(|e| format!("读取音频参数失败：{e}"))?;
            let channels = actual_type
                .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
                .unwrap_or(2)
                .clamp(1, 8) as u16;
            let sample_rate = actual_type
                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .unwrap_or(48000);
            let block_align = channels * 4;

            let fmt = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                nChannels: channels,
                nSamplesPerSec: sample_rate,
                nAvgBytesPerSec: sample_rate * block_align as u32,
                nBlockAlign: block_align,
                wBitsPerSample: 32,
                cbSize: 0,
            };

            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("初始化音频设备枚举器失败：{e}"))?;
            let speaker = open_device(&enumerator, speaker_device_id, eRender)?;
            let audio_client: IAudioClient = speaker
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("打开本机扬声器失败：{e}"))?;

            // 120ms shared buffer with automatic Windows PCM/SRC conversion
            let buffer_duration_100ns = 1_200_000i64;
            audio_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    buffer_duration_100ns,
                    0,
                    &fmt,
                    None,
                )
                .map_err(|e| format!("初始化本机扬声器播放流失败：{e}"))?;

            let buffer_frames = audio_client
                .GetBufferSize()
                .map_err(|e| format!("获取播放缓冲区大小失败：{e}"))?;
            let render_client: IAudioRenderClient = audio_client
                .GetService()
                .map_err(|e| format!("获取音频渲染服务失败：{e}"))?;

            audio_client
                .Start()
                .map_err(|e| format!("启动扬声器播放失败：{e}"))?;

            let mut pcm_queue: Vec<f32> = Vec::new();
            let mut read_offset = 0usize;
            let mut eof = false;

            while generation.load(Ordering::SeqCst) == my_gen {
                // Fill queue from Media Foundation if running low
                while !eof && (pcm_queue.len().saturating_sub(read_offset)) < (sample_rate as usize / 10) * channels as usize {
                    if read_offset > 0 && read_offset >= pcm_queue.len() {
                        pcm_queue.clear();
                        read_offset = 0;
                    } else if read_offset > 32768 {
                        pcm_queue.drain(..read_offset);
                        read_offset = 0;
                    }

                    let mut flags = 0u32;
                    let mut sample = None;
                    reader
                        .ReadSample(stream_idx, 0, None, Some(&mut flags), None, Some(&mut sample))
                        .map_err(|e| format!("读取音频数据失败：{e}"))?;
                    if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                        eof = true;
                        break;
                    }
                    if let Some(sample) = sample {
                        let buffer = sample
                            .ConvertToContiguousBuffer()
                            .map_err(|e| format!("获取音频解码缓冲区失败：{e}"))?;
                        let mut ptr = std::ptr::null_mut();
                        let mut cur_len = 0u32;
                        buffer
                            .Lock(&mut ptr, None, Some(&mut cur_len))
                            .map_err(|e| format!("锁定音频解码缓冲区失败：{e}"))?;
                        let float_count = (cur_len as usize) / 4;
                        if !ptr.is_null() && float_count > 0 {
                            let slice = std::slice::from_raw_parts(ptr as *const f32, float_count);
                            pcm_queue.extend_from_slice(slice);
                        }
                        let _ = buffer.Unlock();
                    }
                }

                let padding = audio_client.GetCurrentPadding().unwrap_or(0);
                let avail_frames = buffer_frames.saturating_sub(padding) as usize;
                let remaining_frames = (pcm_queue.len().saturating_sub(read_offset)) / channels as usize;

                if remaining_frames == 0 {
                    if eof {
                        if padding == 0 {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(12));
                        continue;
                    }
                    std::thread::sleep(Duration::from_millis(8));
                    continue;
                }

                let frames_to_write = avail_frames.min(remaining_frames);
                if frames_to_write > 0 {
                    let dst_ptr = render_client
                        .GetBuffer(frames_to_write as u32)
                        .map_err(|e| format!("写入播放缓冲失败：{e}"))?;
                    let vol = f32::from_bits(volume_bits.load(Ordering::Relaxed)).clamp(0.0, 2.5);
                    let sample_count = frames_to_write * channels as usize;
                    let dst = std::slice::from_raw_parts_mut(dst_ptr as *mut f32, sample_count);
                    let src = &pcm_queue[read_offset..read_offset + sample_count];
                    for (out_s, &in_s) in dst.iter_mut().zip(src.iter()) {
                        let s = in_s * vol;
                        let a = s.abs();
                        *out_s = if a <= 0.95 {
                            s
                        } else {
                            let excess = a - 0.95;
                            (0.95 + excess / (1.0 + 20.0 * excess)).copysign(s).clamp(-1.0, 1.0)
                        };
                    }
                    render_client
                        .ReleaseBuffer(frames_to_write as u32, 0)
                        .map_err(|e| format!("提交播放缓冲失败：{e}"))?;
                    read_offset += sample_count;
                } else {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }

            let _ = audio_client.Stop();
            Ok(())
        }
    }

    pub fn run_mic_test(
        mic_device_id: &str,
        speaker_device_id: Option<&str>,
        my_gen: u64,
        generation: &AtomicU64,
        loopback_flag: &AtomicBool,
        state: &Arc<Mutex<MicTestSnapshot>>,
    ) -> Result<(), String> {
        unsafe {
            let _com = ComGuard::enter();
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("无法初始化 Windows 音频设备枚举器：{e}"))?;

            let mic = open_device(&enumerator, Some(mic_device_id), eCapture)?;
            let capture_client: IAudioClient = mic
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("无法打开所选麦克风：{e}"))?;

            let mix_ptr = capture_client
                .GetMixFormat()
                .map_err(|e| format!("读取麦克风格式失败：{e}"))?;
            let mix_channels = (*mix_ptr).nChannels.clamp(1, 2);
            let mix_rate = (*mix_ptr).nSamplesPerSec.clamp(8000, 192000);
            CoTaskMemFree(Some(mix_ptr as *const core::ffi::c_void));

            let float_fmt = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                nChannels: mix_channels,
                nSamplesPerSec: mix_rate,
                nAvgBytesPerSec: mix_rate * (mix_channels as u32) * 4,
                nBlockAlign: mix_channels * 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };

            capture_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    500_000, // 50ms
                    0,
                    &float_fmt,
                    None,
                )
                .map_err(|e| format!("初始化麦克风采集失败：{e}"))?;
            let cap_service: IAudioCaptureClient = capture_client
                .GetService()
                .map_err(|e| format!("获取麦克风采集服务失败：{e}"))?;

            // Optional local speaker loopback so user can hear themselves immediately
            let render_bundle: Option<(IAudioClient, IAudioRenderClient, u32)> =
                if let Ok(speaker) = open_device(&enumerator, speaker_device_id, eRender) {
                    if let Ok(rc) = speaker.Activate::<IAudioClient>(CLSCTX_ALL, None) {
                        if rc
                            .Initialize(
                                AUDCLNT_SHAREMODE_SHARED,
                                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                                800_000,
                                0,
                                &float_fmt,
                                None,
                            )
                            .is_ok()
                        {
                            if let (Ok(buf_frames), Ok(svc)) =
                                (rc.GetBufferSize(), rc.GetService::<IAudioRenderClient>())
                            {
                                let _ = rc.Start();
                                Some((rc, svc, buf_frames))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };

            capture_client
                .Start()
                .map_err(|e| format!("启动麦克风测试失败：{e}"))?;

            let mut smoothed_db = -90.0f32;
            while generation.load(Ordering::SeqCst) == my_gen {
                let mut packet_frames = cap_service.GetNextPacketSize().unwrap_or(0);
                if packet_frames == 0 {
                    // Decay meter smoothly when quiet
                    smoothed_db = (smoothed_db - 2.5).max(-90.0);
                    if let Ok(mut st) = state.lock() {
                        if generation.load(Ordering::SeqCst) == my_gen {
                            st.rms_db = smoothed_db;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(12));
                    continue;
                }

                while packet_frames > 0 && generation.load(Ordering::SeqCst) == my_gen {
                    let mut data_ptr = std::ptr::null_mut();
                    let mut num_frames = 0u32;
                    let mut flags = 0u32;
                    if cap_service
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }

                    let sample_count = (num_frames as usize) * (mix_channels as usize);
                    let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0
                        || data_ptr.is_null()
                        || sample_count == 0;

                    let db = if silent {
                        -90.0
                    } else {
                        let slice = std::slice::from_raw_parts(data_ptr as *const f32, sample_count);
                        if loopback_flag.load(Ordering::Relaxed) {
                            if let Some((ref rc, ref rsvc, buf_frames)) = render_bundle {
                                let padding = rc.GetCurrentPadding().unwrap_or(buf_frames);
                                let avail = buf_frames.saturating_sub(padding);
                                let to_write = num_frames.min(avail);
                                if to_write > 0 {
                                    if let Ok(dst_ptr) = rsvc.GetBuffer(to_write) {
                                        let write_samples =
                                            (to_write as usize) * (mix_channels as usize);
                                        let dst = std::slice::from_raw_parts_mut(
                                            dst_ptr as *mut f32,
                                            write_samples,
                                        );
                                        dst.copy_from_slice(&slice[..write_samples]);
                                        let _ = rsvc.ReleaseBuffer(to_write, 0);
                                    }
                                }
                            }
                        }
                        samples_rms_db(slice)
                    };

                    smoothed_db = if db > smoothed_db {
                        smoothed_db * 0.3 + db * 0.7
                    } else {
                        smoothed_db * 0.75 + db * 0.25
                    };
                    if let Ok(mut st) = state.lock() {
                        if generation.load(Ordering::SeqCst) == my_gen {
                            st.rms_db = smoothed_db;
                        }
                    }

                    let _ = cap_service.ReleaseBuffer(num_frames);
                    packet_frames = cap_service.GetNextPacketSize().unwrap_or(0);
                }
            }

            let _ = capture_client.Stop();
            if let Some((rc, _, _)) = render_bundle {
                let _ = rc.Stop();
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::MicTestSnapshot;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
    use std::sync::{Arc, Mutex};

    pub fn play_file_locally(
        _path: &str,
        _speaker_device_id: Option<&str>,
        _my_gen: u64,
        _generation: &AtomicU64,
        _volume_bits: &AtomicU32,
    ) -> Result<(), String> {
        Err("Native local playback is only supported on Windows".into())
    }

    pub fn run_mic_test(
        _mic_device_id: &str,
        _speaker_device_id: Option<&str>,
        _my_gen: u64,
        _generation: &AtomicU64,
        _loopback_flag: &AtomicBool,
        _state: &Arc<Mutex<MicTestSnapshot>>,
    ) -> Result<(), String> {
        Err("Native microphone testing is only supported on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rms_db_handles_silence_and_full_scale() {
        assert_eq!(samples_rms_db(&[]), -90.0);
        assert_eq!(samples_rms_db(&[0.0, 0.0, 0.0]), -90.0);
        assert!((samples_rms_db(&[1.0, -1.0, 1.0, -1.0]) - 0.0).abs() < 0.01);
        let half = samples_rms_db(&[0.5, -0.5]);
        assert!(half > -6.5 && half < -5.5);
    }

    #[test]
    fn local_sfx_player_stop_clears_state() {
        let player = LocalSfxPlayer::new(0.8);
        player.set_volume(0.5);
        player.stop();
        let snap = player.snapshot();
        assert!(!snap.playing);
        assert!(snap.path.is_none());
    }
}
