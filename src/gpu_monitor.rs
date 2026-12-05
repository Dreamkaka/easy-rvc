//! Low-overhead Windows native GPU & VRAM telemetry via DXGI + PDH performance counters.
//! Works identically across AMD Radeon (e.g. RX 9070), NVIDIA, and Intel GPUs even before Python starts.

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
}

impl GpuMonitor {
    pub fn start() -> Self {
        let stats = Arc::new(Mutex::new(GpuStats::default()));
        let shared = Arc::clone(&stats);

        #[cfg(windows)]
        std::thread::spawn(move || {
            win_gpu::run_monitor_loop(shared);
        });

        #[cfg(not(windows))]
        let _ = shared;

        Self { stats }
    }

    pub fn snapshot(&self) -> GpuStats {
        self.stats.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

#[cfg(windows)]
mod win_gpu {
    use super::GpuStats;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    };
    use windows::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
        PDH_MORE_DATA,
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
                    let vram = desc.DedicatedVideoMemory;
                    if vram > best_vram_bytes {
                        best_vram_bytes = vram;
                        let nul = desc
                            .Description
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(desc.Description.len());
                        let name = String::from_utf16_lossy(&desc.Description[..nul])
                            .trim()
                            .to_string();
                        if !name.is_empty() {
                            best_name = Some(name);
                        }
                    }
                }
            }

            let total_gb = (best_vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
            (best_name, total_gb)
        }
    }

    unsafe fn read_counter_sum(counter: PDH_HCOUNTER, max_per_engine_group: bool) -> Option<f64> {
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

        let mut buf = vec![0u8; buf_size as usize];
        let items_ptr = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        let status2 = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            Some(items_ptr),
        );
        if status2 != 0 {
            return None;
        }

        let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
        if max_per_engine_group {
            // Group by engine type (3D, Compute, Copy, Video) and take max engine utilization
            let mut by_eng: std::collections::HashMap<String, f64> =
                std::collections::HashMap::new();
            for item in items {
                if item.FmtValue.CStatus == 0 {
                    let val = item.FmtValue.Anonymous.doubleValue;
                    if val.is_finite() && val >= 0.0 {
                        let name = item.szName.to_string().unwrap_or_default().to_lowercase();
                        let eng_key = name
                            .split("engtype_")
                            .nth(1)
                            .unwrap_or("3d")
                            .to_string();
                        *by_eng.entry(eng_key).or_insert(0.0) += val;
                    }
                }
            }
            let max_val = by_eng.values().copied().fold(0.0f64, f64::max);
            Some(max_val.clamp(0.0, 100.0))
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

    pub fn run_monitor_loop(shared: Arc<Mutex<GpuStats>>) {
        let (gpu_name, total_vram_gb) = detect_primary_adapter();
        if let Ok(mut s) = shared.lock() {
            s.gpu_name = gpu_name.clone();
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

            loop {
                std::thread::sleep(Duration::from_millis(1000));
                if PdhCollectQueryData(query) != 0 {
                    continue;
                }

                let util = if has_util {
                    read_counter_sum(util_counter, true).unwrap_or(0.0) as f32
                } else {
                    0.0
                };
                let used_bytes = if has_vram {
                    read_counter_sum(vram_counter, false).unwrap_or(0.0)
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

            #[allow(unreachable_code)]
            {
                let _ = PdhCloseQuery(query);
            }
        }
    }
}
