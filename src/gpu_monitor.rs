//! Low-overhead Windows native GPU & VRAM telemetry via DXGI + PDH performance counters.
//! Zero per-tick heap allocations; pauses collection automatically when minimized to tray.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub struct GpuStats {
    pub gpu_name: Option<String>,
    pub gpu_util_pct: f32,
    pub vram_used_gb: f32,
    pub vram_total_gb: f32,
    pub vram_pct: f32,
}

pub struct GpuMonitor {
    stats: Arc<Mutex<GpuStats>>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl GpuMonitor {
    pub fn start() -> Self {
        let stats = Arc::new(Mutex::new(GpuStats::default()));
        let paused = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        #[cfg(windows)]
        {
            let shared = Arc::clone(&stats);
            let p = Arc::clone(&paused);
            let s = Arc::clone(&stop);
            std::thread::spawn(move || win_gpu::run_monitor_loop(shared, p, s));
        }

        Self { stats, paused, stop }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> GpuStats {
        self.stats.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for GpuMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
mod win_gpu {
    use super::GpuStats;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW,
    };
    use windows_core::w;

    fn detect_primary_adapter() -> (Option<String>, f32) {
        unsafe {
            let Ok(factory): Result<IDXGIFactory1, _> = CreateDXGIFactory1() else {
                return (None, 0.0);
            };
            let mut best_name: Option<String> = None;
            let mut best_vram_bytes: usize = 0;

            let mut idx = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(idx) {
                idx += 1;
                if let Ok(desc) = adapter.GetDesc1() {
                    if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                        continue;
                    }
                    if desc.DedicatedVideoMemory > best_vram_bytes {
                        best_vram_bytes = desc.DedicatedVideoMemory;
                        let nul = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                        let name = String::from_utf16_lossy(&desc.Description[..nul]).trim().to_string();
                        if !name.is_empty() {
                            best_name = Some(name);
                        }
                    }
                }
            }
            (best_name, (best_vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) as f32)
        }
    }

    fn classify_engine_bucket(wide: &[u16]) -> usize {
        // Match ASCII suffix after "engtype_" directly on UTF-16 slice (zero heap allocation).
        const PREFIX: &[u16] = &[b'e' as u16, b'n' as u16, b'g' as u16, b't' as u16, b'y' as u16, b'p' as u16, b'e' as u16, b'_' as u16];
        let pos = wide.windows(PREFIX.len()).position(|w| {
            w.iter()
                .zip(PREFIX.iter())
                .all(|(&a, &b)| (a | 0x20) == b || a == b)
        });
        let Some(start) = pos.map(|p| p + PREFIX.len()) else {
            return 0;
        };
        let first = wide.get(start).copied().unwrap_or(0) as u8 | 0x20;
        match first {
            b'3' => 0, // 3D
            b'c' => {
                // Compute vs Copy
                if (wide.get(start + 2).copied().unwrap_or(0) as u8 | 0x20) == b'm' {
                    1
                } else {
                    2
                }
            }
            b'v' => 3, // Video
            b'g' => 4, // Graphics
            _ => 5,
        }
    }

    unsafe fn read_counter_sum(
        counter: PDH_HCOUNTER,
        max_per_engine_group: bool,
        scratch: &mut Vec<u8>,
    ) -> Option<f64> {
        let mut buf_size = 0u32;
        let mut item_count = 0u32;
        let status = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            None,
        );
        if status != PDH_MORE_DATA as u32 || buf_size == 0 || item_count == 0 {
            return None;
        }
        if scratch.len() < buf_size as usize {
            scratch.resize(buf_size as usize, 0);
        }
        let items_ptr = scratch.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            Some(items_ptr),
        ) != 0
        {
            return None;
        }

        let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
        if max_per_engine_group {
            let mut buckets = [0.0f64; 6];
            for item in items {
                if item.FmtValue.CStatus == 0 {
                    let val = item.FmtValue.Anonymous.doubleValue;
                    if val.is_finite() && val >= 0.0 && !item.szName.is_null() {
                        let wide = item.szName.as_wide();
                        buckets[classify_engine_bucket(wide)] += val;
                    }
                }
            }
            Some(buckets.into_iter().fold(0.0f64, f64::max).clamp(0.0, 100.0))
        } else {
            let mut best = 0.0f64;
            for item in items {
                if item.FmtValue.CStatus == 0 {
                    let val = item.FmtValue.Anonymous.doubleValue;
                    if val.is_finite() && val > best {
                        best = val;
                    }
                }
            }
            Some(best)
        }
    }

    pub fn run_monitor_loop(
        shared: Arc<Mutex<GpuStats>>,
        paused: Arc<AtomicBool>,
        stop: Arc<AtomicBool>,
    ) {
        let (gpu_name, total_vram_gb) = detect_primary_adapter();
        if let Ok(mut s) = shared.lock() {
            s.gpu_name = gpu_name;
            s.vram_total_gb = total_vram_gb;
        }

        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return;
            }
            let mut util_counter = PDH_HCOUNTER::default();
            let mut vram_counter = PDH_HCOUNTER::default();
            let has_util = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut util_counter,
            ) == 0;
            let has_vram = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                0,
                &mut vram_counter,
            ) == 0;
            let _ = PdhCollectQueryData(query);
            let mut scratch = Vec::with_capacity(16 * 1024);

            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1000));
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if paused.load(Ordering::Relaxed) || PdhCollectQueryData(query) != 0 {
                    continue;
                }
                let util = if has_util {
                    read_counter_sum(util_counter, true, &mut scratch).unwrap_or(0.0) as f32
                } else {
                    0.0
                };
                let used_bytes = if has_vram {
                    read_counter_sum(vram_counter, false, &mut scratch).unwrap_or(0.0)
                } else {
                    0.0
                };
                let used_gb = (used_bytes / (1024.0 * 1024.0 * 1024.0)) as f32;
                let pct = if total_vram_gb > 0.01 {
                    ((used_gb / total_vram_gb) * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                if let Ok(mut s) = shared.lock() {
                    s.gpu_util_pct = util;
                    s.vram_used_gb = used_gb;
                    s.vram_total_gb = total_vram_gb;
                    s.vram_pct = pct;
                }
            }
            let _ = PdhCloseQuery(query);
        }
    }
}
