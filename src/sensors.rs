// Sensor collection: CPU load/freq, RAM, GPU (ADL), time.

use crate::adl::{Adl, GpuMetrics};
use crate::nvml::Nvml;
use crate::hwshm::HwShm;
use crate::hwinfo::Hwinfo;
use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2, IF_TYPE_SOFTWARE_LOOPBACK};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Storage::FileSystem::CreateFileW;
use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
use windows_sys::Win32::System::IO::DeviceIoControl;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FileTime {
    lo: u32,
    hi: u32,
}

impl FileTime {
    fn as_u64(&self) -> u64 {
        ((self.hi as u64) << 32) | self.lo as u64
    }
}

#[repr(C)]
#[derive(Default)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ProcessorPowerInformation {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveOutGetVolume(hwo: *mut std::ffi::c_void, pdw_volume: *mut u32) -> u32;
}

#[link(name = "powrprof")]
unsafe extern "system" {
    fn CallNtPowerInformation(
        level: i32,
        input: *const u8,
        input_len: u32,
        output: *mut u8,
        output_len: u32,
    ) -> i32;
}

pub struct Sensors {
    last_idle: u64,
    last_kernel: u64,
    last_user: u64,
    pub cpu_load: f32,
    pub cpu_freq_mhz: f32,
    pub ram_load: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    adl: Option<Adl>,
    nvml: Option<Nvml>,
    hwshm: Option<HwShm>,
    pub gpu: GpuMetrics,
    hw: Option<Hwinfo>,
    pub cpu_temp: Option<f32>,
    pub cpu_power: Option<f32>,
    pub cpu_fan: Option<f32>,
    pub cpu_pump: Option<f32>,
    pub fan_cases: Vec<f32>,
    fan_case_want: Vec<String>,
    pub hdd_temp: Option<f32>,
    pub volume_pct: f32,
    pub hdd_load: f32,
    disk_handles: Vec<isize>,
    disk_last: Option<(i64, i64)>,
    pub net_up_bps: f64,
    pub net_down_bps: f64,
    pub net_if: String,
    net_state: Option<(u64, u64, std::time::Instant)>,
    // data-source selections from config (original app's "源" settings)
    pub cpu_temp_sensor: String,
    pub cpu_fan_sensor: String,
    pub cpu_pump_sensor: String,
    pub hdd_index: i32,
    pub skip_disk: bool,
    net_want: String,
}

impl Sensors {
    pub fn new() -> Self {
        let adl0: Option<Adl> = Adl::new().ok();
        let nv0 = if adl0.is_none() { Nvml::new().ok() } else { None };
        let mut s = Sensors {
            last_idle: 0,
            last_kernel: 0,
            last_user: 0,
            cpu_load: 0.0,
            cpu_freq_mhz: 0.0,
            ram_load: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            adl: adl0,
            nvml: nv0,
            hwshm: HwShm::open(),
            gpu: GpuMetrics::default(),
            hw: {
                let dll = crate::hwinfo::default_dll_path();
                Hwinfo::open(&dll).ok()
            },
            cpu_temp: None,
            cpu_power: None,
            cpu_fan: None,
            cpu_pump: None,
            fan_cases: Vec::new(),
            fan_case_want: Vec::new(),
            hdd_temp: None,
            volume_pct: 0.0,
            hdd_load: 0.0,
            disk_handles: open_disk_handles(-1),
            disk_last: None,
            net_up_bps: 0.0,
            net_down_bps: 0.0,
            net_if: String::new(),
            net_state: None,
            cpu_temp_sensor: String::new(),
            cpu_fan_sensor: String::new(),
            cpu_pump_sensor: String::new(),
            hdd_index: -1,
            skip_disk: false,
            net_want: String::new(),
        };
        s.update();
        s
    }

    /// Apply the data-source choices from the config (sensor sub-names, drive, NIC...).
    pub fn apply_cfg(&mut self, cfg: &crate::config::AppConfig) {
        self.cpu_temp_sensor = cfg.cpu_temp_sensor_sub_name.trim().to_string();
        self.cpu_fan_sensor = cfg.cpu_fan_sensor_sub_name.trim().to_string();
        self.cpu_pump_sensor = cfg.cpu_pump_sensor_sub_name.trim().to_string();
        self.fan_case_want = cfg
            .fan_case_sensor_sub_names
            .iter()
            .map(|v| v.trim().to_string())
            .take(4)
            .collect();
        let old_hdd = self.hdd_index;
        self.hdd_index = cfg.hdd_index;
        self.skip_disk = cfg.is_un_read_hard_disk;
        let net = cfg.netcard_name.trim().to_string();
        if net != self.net_want {
            self.net_want = net;
            self.net_state = None;
        }
        if old_hdd != self.hdd_index || self.skip_disk {
            self.disk_handles = open_disk_handles(if self.skip_disk { -2 } else { self.hdd_index });
            self.disk_last = None;
        }
    }

    pub fn update(&mut self) {
        // CPU load
        unsafe {
            let (mut i, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default());
            if GetSystemTimes(&mut i, &mut k, &mut u) != 0 {
                let (ii, kk, uu) = (i.as_u64(), k.as_u64(), u.as_u64());
                if self.last_kernel != 0 {
                    let di = ii - self.last_idle;
                    let dk = kk - self.last_kernel;
                    let du = uu - self.last_user;
                    let tot = (dk + du) as f64;
                    if tot > 0.0 {
                        self.cpu_load = ((tot - di as f64) / tot * 100.0) as f32;
                    }
                }
                self.last_idle = ii;
                self.last_kernel = kk;
                self.last_user = uu;
            }
        }
        // PDH "% Processor Utility" (same as Task Manager); fallback stays GetSystemTimes above
        let (pdh_load, pdh_freq) = cpu_pdh_metrics();
        if let Some(l) = pdh_load {
            self.cpu_load = l.clamp(0.0, 100.0);
        }

        // CPU frequency (average across cores)
        unsafe {
            let n = 64usize;
            let mut buf = vec![ProcessorPowerInformation::default(); n];
            let rc = CallNtPowerInformation(
                11, // ProcessorInformation
                std::ptr::null(),
                0,
                buf.as_mut_ptr() as *mut u8,
                (n * std::mem::size_of::<ProcessorPowerInformation>()) as u32,
            );
            if rc == 0 {
                let cores = num_cpus();
                let mut sum = 0f32;
                let mut cnt = 0f32;
                for c in buf.iter().take(cores.min(n)) {
                    if c.current_mhz > 0 {
                        sum += c.current_mhz as f32;
                        cnt += 1.0;
                    }
                }
                if cnt > 0.0 {
                    self.cpu_freq_mhz = sum / cnt;
                }
            }
        }
        // boost-aware from PDH % Processor Performance x base frequency
        if let Some(f) = pdh_freq {
            self.cpu_freq_mhz = f;
        }

        // RAM
        unsafe {
            let mut m = MemoryStatusEx::default();
            m.dw_length = std::mem::size_of::<MemoryStatusEx>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                self.ram_load = m.dw_memory_load as f32;
                let total = m.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0);
                let avail = m.ull_avail_phys as f64 / (1024.0 * 1024.0 * 1024.0);
                self.ram_total_gb = total as f32;
                self.ram_used_gb = (total - avail) as f32;
            }
        }

        // disk temperature: direct IOCTL (no admin, no HWiNFO); HWiNFO is the fallback below
        self.hdd_temp = if self.skip_disk {
            None
        } else {
            let idx = if self.hdd_index >= 0 { self.hdd_index as u32 } else { 0 };
            disk_temp_ioctl(idx)
        };

        // HWiNFO SDK (CPU temp/power/fan, drive temps, GPU incl. power) — needs admin
        let mut gpu_sdk: Option<GpuMetrics> = None;
        if let Some(hw) = &self.hw {
            let rs = hw.scan();
            let want_t = self.cpu_temp_sensor.trim();
            // configured name first, then the classic default, then any CPU temperature
            self.cpu_temp = rs
                .iter()
                .find(|r| r.kind == "temp" && !want_t.is_empty() && r.name == want_t && r.dev.contains("CPU"))
                .or_else(|| rs.iter().find(|r| r.kind == "temp" && !want_t.is_empty() && r.name == want_t))
                .or_else(|| rs.iter().find(|r| r.kind == "temp" && r.name == "Tctl/Tdie"))
                .or_else(|| rs.iter().find(|r| r.kind == "temp" && r.dev.contains("CPU")))
                .map(|r| r.value as f32);
            self.cpu_power = hw.find(&rs, "power", "CPU Package Power").map(|r| r.value as f32);
            let want_f = self.cpu_fan_sensor.trim();
            // configured name first, then the classic "CPU" header, then any non-GPU fan
            self.cpu_fan = rs
                .iter()
                .find(|r| r.kind == "fan" && !want_f.is_empty() && r.name == want_f && !r.dev.contains("GPU"))
                .or_else(|| rs.iter().find(|r| r.kind == "fan" && !want_f.is_empty() && r.name == want_f))
                .or_else(|| rs.iter().find(|r| r.kind == "fan" && r.name == "CPU"))
                .or_else(|| rs.iter().find(|r| r.kind == "fan" && !r.dev.contains("GPU")))
                .map(|r| r.value as f32);
            let want_p = self.cpu_pump_sensor.trim();
            self.cpu_pump = if want_p.is_empty() {
                None
            } else {
                rs.iter()
                    .find(|r| r.kind == "fan" && r.name == want_p && !r.dev.contains("GPU"))
                    .or_else(|| rs.iter().find(|r| r.kind == "fan" && r.name == want_p))
                    .map(|r| r.value as f32)
            };
            if self.hdd_temp.is_none() && !self.skip_disk {
                let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
                let cands: Vec<&crate::hwinfo::Reading> = rs
                    .iter()
                    .filter(|r| r.kind == "temp" && r.name == "Drive Temperature" && seen.insert(r.dev.as_str()))
                    .collect();
                let idx = if self.hdd_index >= 0 { self.hdd_index as usize } else { 0 };
                self.hdd_temp = cands.get(idx).map(|r| r.value as f32);
            }
            {
                let mut v: Vec<f32> = Vec::with_capacity(self.fan_case_want.len());
                for w in &self.fan_case_want {
                    if w.is_empty() {
                        v.push(f32::NAN);
                        continue;
                    }
                    let val = rs
                        .iter()
                        .find(|r| r.kind == "fan" && r.name == *w && !r.dev.contains("GPU"))
                        .or_else(|| rs.iter().find(|r| r.kind == "fan" && r.name == *w))
                        .map(|r| r.value as f32)
                        .unwrap_or(f32::NAN);
                    v.push(val);
                }
                self.fan_cases = v;
            }
            gpu_sdk = gpu_from_readings(&rs);
        }

        // disk activity % — handles stay open so counters accumulate; use deltas
        unsafe {
            if self.disk_handles.is_empty() {
                self.hdd_load = 0.0;
            }
            let mut q: i64 = 0;
            let mut idle: i64 = 0;
            for &h in &self.disk_handles {
                let mut dp = std::mem::zeroed::<DISK_PERFORMANCE>();
                let mut ret = 0u32;
                let ok = DeviceIoControl(
                    h,
                    IOCTL_DISK_PERFORMANCE,
                    std::ptr::null(),
                    0,
                    &mut dp as *mut _ as *mut _,
                    std::mem::size_of::<DISK_PERFORMANCE>() as u32,
                    &mut ret,
                    std::ptr::null_mut(),
                );
                if ok != 0 && dp.QueryTime > 0 {
                    q += dp.QueryTime;
                    idle += dp.IdleTime;
                }
            }
            if let Some((lq, li)) = self.disk_last {
                let dq = q - lq;
                let di = idle - li;
                if dq > 0 {
                    let v = ((dq - di) as f64 / dq as f64) * 100.0;
                    self.hdd_load = v.clamp(0.0, 100.0) as f32;
                }
            }
            if q > 0 {
                self.disk_last = Some((q, idle));
            }
        }

        // master volume: Core Audio (tracks the Windows volume slider), else legacy winmm
        if let Some(v) = master_volume_pct() {
            self.volume_pct = v;
        } else {
            unsafe {
                let mut v = 0u32;
                if waveOutGetVolume(std::ptr::null_mut(), &mut v) == 0 {
                    let l = (v & 0xFFFF) as f32;
                    let r = (v >> 16) as f32;
                    self.volume_pct = ((l + r) / 2.0) / 65535.0 * 100.0;
                }
            }
        }

        // network throughput (GetIfTable2)
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table) == 0 && !table.is_null() {
                let n = (*table).NumEntries as usize;
                let rows = std::slice::from_raw_parts((*table).Table.as_ptr() as *const MIB_IF_ROW2, n);
                let alias_of = |r: &MIB_IF_ROW2| -> String {
                    let raw = &r.Alias;
                    let end = raw.iter().position(|c| *c == 0).unwrap_or(raw.len());
                    String::from_utf16_lossy(&raw[..end])
                };
                let want = self.net_want.trim().to_string();
                let mut best: Option<&MIB_IF_ROW2> = None;
                if !want.is_empty() {
                    for r in rows {
                        if alias_of(r) == want && r.Type != IF_TYPE_SOFTWARE_LOOPBACK {
                            best = Some(r);
                            break;
                        }
                    }
                }
                if best.is_none() {
                    for r in rows {
                        if r.OperStatus == IfOperStatusUp
                            && r.Type != IF_TYPE_SOFTWARE_LOOPBACK
                            && (r.InterfaceAndOperStatusFlags._bitfield & 1) != 0
                        {
                            if best.map_or(true, |b| r.ReceiveLinkSpeed > b.ReceiveLinkSpeed) {
                                best = Some(r);
                            }
                        }
                    }
                }
                if let Some(r) = best {
                    let alias: String = {
                        let raw = &r.Alias;
                        let end = raw.iter().position(|c| *c == 0).unwrap_or(raw.len());
                        String::from_utf16_lossy(&raw[..end])
                    };
                    if self.net_if != alias {
                        self.net_if = alias;
                        self.net_state = None;
                    }
                    let now = std::time::Instant::now();
                    if let Some((li, lo, lt)) = self.net_state {
                        let dt = now.duration_since(lt).as_secs_f64();
                        if dt > 0.2 {
                            self.net_down_bps = r.InOctets.saturating_sub(li) as f64 / dt;
                            self.net_up_bps = r.OutOctets.saturating_sub(lo) as f64 / dt;
                            self.net_state = Some((r.InOctets, r.OutOctets, now));
                        }
                    } else {
                        self.net_state = Some((r.InOctets, r.OutOctets, now));
                    }
                }
                FreeMibTable(table as *const std::ffi::c_void);
            }
        }

        let mut vendor: Option<GpuMetrics> = None;
        if let Some(a) = &self.adl {
            if let Some(d) = a.query(0) {
                let mut m = GpuMetrics::from_pmlog(&d);
                if m.gfx_clk_mhz <= 0.0 {
                    // occasional stale PMLog sample (clk/act both 0): retry once
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    if let Some(d2) = a.query(0) {
                        let m2 = GpuMetrics::from_pmlog(&d2);
                        if m2.gfx_clk_mhz > 0.0 {
                            m = m2;
                        }
                    }
                    if m.gfx_clk_mhz <= 0.0 {
                        // still stale: keep previous clock/activity
                        m.gfx_clk_mhz = self.gpu.gfx_clk_mhz;
                        m.gfx_activity_pct = self.gpu.gfx_activity_pct;
                    }
                }
                vendor = Some(m);
            }
        } else if let Some(n) = &self.nvml {
            if let Some(m) = n.query() {
                vendor = Some(m);
            }
        }

        // HWiNFO secondary source (SDK readings already scanned above, else shared memory)
        let mut hw_alt: Option<GpuMetrics> = gpu_sdk;
        if hw_alt.is_none() && vendor.is_none() {
            if self.hwshm.is_none() {
                self.hwshm = HwShm::open();
            }
            if let Some(shm) = &self.hwshm {
                match shm.gpu_metrics() {
                    Some(m) => hw_alt = Some(m),
                    None => self.hwshm = None, // stale mapping; retry OpenFileMapping next update
                }
            }
        }

        let mut m = match vendor {
            Some(v) => v,
            None => hw_alt.unwrap_or_default(),
        };
        if vendor_present(&vendor) {
            if let Some(v) = hw_alt {
                // fill gaps the vendor library does not report on this GPU (fan, hotspot, VRAM temp...)
                if m.temp_edge_c <= 0.0 { m.temp_edge_c = v.temp_edge_c; }
                if m.temp_hotspot_c <= 0.0 { m.temp_hotspot_c = v.temp_hotspot_c; }
                if m.temp_mem_c <= 0.0 { m.temp_mem_c = v.temp_mem_c; }
                if m.gfx_clk_mhz <= 0.0 { m.gfx_clk_mhz = v.gfx_clk_mhz; }
                if m.mem_clk_mhz <= 0.0 { m.mem_clk_mhz = v.mem_clk_mhz; }
                if m.gfx_activity_pct <= 0.0 { m.gfx_activity_pct = v.gfx_activity_pct; }
                if m.gfx_voltage_mv <= 0.0 { m.gfx_voltage_mv = v.gfx_voltage_mv; }
                if m.fan_rpm <= 0.0 { m.fan_rpm = v.fan_rpm; }
                if m.fan_pct <= 0.0 { m.fan_pct = v.fan_pct; }
                if m.board_power_w <= 0.0 { m.board_power_w = v.board_power_w; }
            }
        }
        self.gpu = m;
        if let Some((used, total)) = vram_usage_mb() {
            // low-pass filter: the PDH counter jitters by tens of MB each second
            let prev = self.gpu.vram_used_mb;
            self.gpu.vram_used_mb = if prev > 0.0 { prev * 0.7 + used * 0.3 } else { used };
            self.gpu.vram_total_mb = total;
        }
    }
}

fn num_cpus() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8)
}

fn open_disk_handles(hdd_index: i32) -> Vec<isize> {
    let mut v = Vec::new();
    let idxs: Vec<u32> = if hdd_index >= 0 { vec![hdd_index as u32] } else { (0..4).collect() };
    for n in idxs {
        let path: Vec<u16> = format!("\\\\.\\PhysicalDrive{}\0", n).encode_utf16().collect();
        let h = unsafe { CreateFileW(path.as_ptr(), 0, 3, std::ptr::null(), 3, 0, 0) };
        if h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            v.push(h);
        }
    }
    v
}

/// Build GPU metrics from HWiNFO SDK readings (all vendors; includes Total Board Power when present).
fn gpu_from_readings(rs: &[crate::hwinfo::Reading]) -> Option<GpuMetrics> {
    let gpu = |kind: &str, name: &str| -> Option<f64> {
        rs.iter().find(|r| r.dev.contains("GPU") && r.kind == kind && r.name == name).map(|r| r.value)
    };
    let mut m = GpuMetrics::default();
    let mut n = 0;
    if let Some(v) = gpu("temp", "GPU Temperature") { m.temp_edge_c = v as f32; n += 1; }
    if let Some(v) = gpu("temp", "GPU Hot Spot Temperature") { m.temp_hotspot_c = v as f32; n += 1; }
    if let Some(v) = gpu("temp", "GPU Memory Junction Temperature") { m.temp_mem_c = v as f32; n += 1; }
    if let Some(v) = gpu("clock", "GPU Clock") { m.gfx_clk_mhz = v as f32; n += 1; }
    if let Some(v) = gpu("clock", "GPU Memory Clock") { m.mem_clk_mhz = v as f32; n += 1; }
    if let Some(v) = gpu("usage", "GPU Utilization") { m.gfx_activity_pct = v as f32; n += 1; }
    if let Some(v) = gpu("usage", "GPU Memory Controller Utilization") { m.mem_activity_pct = v as f32; n += 1; }
    if let Some(v) = gpu("fan", "GPU Fan") { m.fan_rpm = v as f32; n += 1; }
    if let Some(v) = gpu("power", "Total Board Power (TBP)") {
        m.board_power_w = v as f32; n += 1;
    } else if let Some(v) = gpu("power", "GPU Power") {
        m.board_power_w = v as f32; n += 1;
    }
    if let Some(v) = gpu("volt", "GPU Core Voltage (VDDCR_GFX)") { m.gfx_voltage_mv = (v * 1000.0) as f32; }
    if n > 0 { Some(m) } else { None }
}

/// VRAM usage in MB: (used, total). Used = Windows PDH counter
/// "\GPU Adapter Memory(*)\Dedicated Usage" (largest adapter, bytes -> MB);
/// total = registry HardwareInformation.qwMemorySize of the display adapter.
fn vram_usage_mb() -> Option<(f32, f32)> {
    let total = vram_total_mb()?;
    let used = vram_dedicated_usage_bytes()? / 1_048_576.0;
    Some((used as f32, total))
}

fn vram_total_mb() -> Option<f32> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_QWORD};
    let mut best: u64 = 0;
    for i in 0..8 {
        let sub = format!(
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{{4d36e968-e325-11ce-bfc1-08002be10318}}\\{:04}\0",
            i
        );
        let sub_w: Vec<u16> = sub.encode_utf16().collect();
        let val: Vec<u16> = "HardwareInformation.qwMemorySize\0".encode_utf16().collect();
        let mut data: u64 = 0;
        let mut sz: u32 = 8;
        let st = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sub_w.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_QWORD,
                std::ptr::null_mut(),
                &mut data as *mut u64 as *mut _,
                &mut sz,
            )
        };
        if st == 0 && data > best {
            best = data;
        }
    }
    if best > 256 * 1024 * 1024 {
        Some((best / 1_048_576) as f32)
    } else {
        None
    }
}

fn vram_dedicated_usage_bytes() -> Option<f64> {
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W,
    };
    unsafe {
        let mut q: isize = 0;
        if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
            return None;
        }
        let path: Vec<u16> = "\\GPU Adapter Memory(*)\\Dedicated Usage\0".encode_utf16().collect();
        let mut c: isize = 0;
        if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        if PdhCollectQueryData(q) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        if PdhCollectQueryData(q) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        let fmt: u32 = 0x0000_0200; // PDH_FMT_DOUBLE
        let mut size: u32 = 0;
        let mut count: u32 = 0;
        let st1 = PdhGetFormattedCounterArrayW(c, fmt, &mut size, &mut count, std::ptr::null_mut());
        if st1 != 0x8000_07D2 {
            PdhCloseQuery(q);
            return None; // not PDH_MORE_DATA
        }
        let mut buf = vec![0u64; (size as usize + 7) / 8 + 8];
        let st2 = PdhGetFormattedCounterArrayW(
            c,
            fmt,
            &mut size,
            &mut count,
            buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W,
        );
        PdhCloseQuery(q);
        if st2 != 0 {
            return None;
        }
        let items = std::slice::from_raw_parts(
            buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
            count as usize,
        );
        let mut max = 0f64;
        for it in items {
            let v = it.FmtValue.Anonymous.doubleValue;
            if v > max {
                max = v;
            }
        }
        if max > 0.0 {
            Some(max)
        } else {
            None
        }
    }
}

/// Real (boost-aware) CPU frequency in MHz from the Windows performance counters:
/// Actual = Processor Frequency (nominal) x "% Processor Performance" / 100.

// ---- Core Audio master volume (default render endpoint) ----
#[repr(C)]
struct ComBase {
    qi: usize,
    addref: usize,
    release: usize,
}

#[repr(C)]
struct ImmDeviceEnumeratorVtbl {
    base: ComBase,
    enum_audio_endpoints: usize,
    get_default_audio_endpoint:
        unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, *mut *mut std::ffi::c_void) -> i32,
    get_device: usize,
    register_notify: usize,
    unregister_notify: usize,
}

#[repr(C)]
struct ImmDeviceVtbl {
    base: ComBase,
    activate: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const windows_sys::core::GUID,
        u32,
        *mut std::ffi::c_void,
        *mut *mut std::ffi::c_void,
    ) -> i32,
    open_property_store: usize,
    get_id: usize,
    get_state: usize,
}

#[repr(C)]
struct AudioEndpointVolumeVtbl {
    base: ComBase,
    register_control_change_notify: usize,
    unregister_control_change_notify: usize,
    get_channel_count: usize,
    set_master_volume_level: usize,
    set_master_volume_level_scalar: usize,
    get_master_volume_level: usize,
    get_master_volume_level_scalar:
        unsafe extern "system" fn(*mut std::ffi::c_void, *mut f32) -> i32,
}

/// Master volume of the default playback device, 0..100 (WASAPI / Core Audio).
fn master_volume_pct() -> Option<f32> {
    use windows_sys::core::GUID;
    use windows_sys::Win32::Media::Audio::MMDeviceEnumerator;
    use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

    const IID_IMMDEVICEENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const IID_IAUDIOENDPOINTVOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
    const E_RENDER: u32 = 0;
    const E_CONSOLE: u32 = 0;

    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);

        let mut enumerator: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &MMDeviceEnumerator,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &IID_IMMDEVICEENUMERATOR,
            &mut enumerator,
        );
        if hr < 0 || enumerator.is_null() {
            return None;
        }

        let enum_vtbl = *(enumerator as *const *const ImmDeviceEnumeratorVtbl);
        let mut device: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = ((*enum_vtbl).get_default_audio_endpoint)(enumerator, E_RENDER, E_CONSOLE, &mut device);
        if hr < 0 || device.is_null() {
            return None;
        }

        let dev_vtbl = *(device as *const *const ImmDeviceVtbl);
        let mut endpoint: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = ((*dev_vtbl).activate)(
            device,
            &IID_IAUDIOENDPOINTVOLUME,
            CLSCTX_ALL,
            std::ptr::null_mut(),
            &mut endpoint,
        );
        if hr < 0 || endpoint.is_null() {
            return None;
        }

        let vol_vtbl = *(endpoint as *const *const AudioEndpointVolumeVtbl);
        let mut scalar: f32 = 0.0;
        let hr = ((*vol_vtbl).get_master_volume_level_scalar)(endpoint, &mut scalar);
        if hr < 0 {
            return None;
        }
        Some((scalar * 100.0).clamp(0.0, 100.0))
    }
}

fn cpu_perf_freq_mhz() -> Option<f32> {
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE,
    };
    unsafe {
        let mut q: isize = 0;
        if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
            return None;
        }
        let p1: Vec<u16> = "\\Processor Information(_Total)\\% Processor Performance\0".encode_utf16().collect();
        let p2: Vec<u16> = "\\Processor Information(_Total)\\Processor Frequency\0".encode_utf16().collect();
        let (mut c1, mut c2): (isize, isize) = (0, 0);
        let ok = PdhAddEnglishCounterW(q, p1.as_ptr(), 0, &mut c1) == 0
            && PdhAddEnglishCounterW(q, p2.as_ptr(), 0, &mut c2) == 0;
        if !ok {
            PdhCloseQuery(q);
            return None;
        }
        let read = |c: isize| -> Option<f64> {
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            if PdhGetFormattedCounterValue(c, 0x0000_0200 /* PDH_FMT_DOUBLE */, std::ptr::null_mut(), &mut v) == 0 {
                Some(v.Anonymous.doubleValue)
            } else {
                None
            }
        };
        if PdhCollectQueryData(q) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
        if PdhCollectQueryData(q) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        let perf = read(c1);
        let freq = read(c2);
        PdhCloseQuery(q);
        match (perf, freq) {
            (Some(p), Some(f)) if f > 0.0 && p > 0.0 => Some((f * p / 100.0) as f32),
            _ => None,
        }
    }
}

/// Names (aliases) of all non-loopback network interfaces, for the settings dialog.
pub fn net_interfaces() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table) == 0 && !table.is_null() {
            let n = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr() as *const MIB_IF_ROW2, n);
            for r in rows {
                if r.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                let raw = &r.Alias;
                let end = raw.iter().position(|c| *c == 0).unwrap_or(raw.len());
                let alias = String::from_utf16_lossy(&raw[..end]);
                if !alias.is_empty() && !out.contains(&alias) {
                    out.push(alias);
                }
            }
            FreeMibTable(table as *const std::ffi::c_void);
        }
    }
    out
}


fn vendor_present(v: &Option<GpuMetrics>) -> bool {
    v.is_some()
}

/// CPU load (% Processor Utility, Task Manager semantics) and boost-aware frequency
/// (Processor Frequency x % Processor Performance / 100) from PDH English counters.
fn cpu_pdh_metrics() -> (Option<f32>, Option<f32>) {
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE,
    };
    unsafe {
        let mut q: isize = 0;
        if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
            return (None, None);
        }
        let add = |path: &str| -> Option<isize> {
            let w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut c: isize = 0;
            if PdhAddEnglishCounterW(q, w.as_ptr(), 0, &mut c) == 0 {
                Some(c)
            } else {
                None
            }
        };
        let c_util = add("\\Processor Information(_Total)\\% Processor Utility");
        let c_perf = add("\\Processor Information(_Total)\\% Processor Performance");
        let c_freq = add("\\Processor Information(_Total)\\Processor Frequency");
        if PdhCollectQueryData(q) != 0 {
            PdhCloseQuery(q);
            return (None, None);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        if PdhCollectQueryData(q) != 0 {
            PdhCloseQuery(q);
            return (None, None);
        }
        let read = |c: Option<isize>| -> Option<f64> {
            let c = c?;
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            if PdhGetFormattedCounterValue(c, 0x0000_0200 /* PDH_FMT_DOUBLE */, std::ptr::null_mut(), &mut v) == 0 {
                Some(v.Anonymous.doubleValue)
            } else {
                None
            }
        };
        let util = read(c_util);
        let perf = read(c_perf);
        let freq = read(c_freq);
        PdhCloseQuery(q);
        let load = util.filter(|v| *v >= 0.0).map(|v| v as f32);
        let f = match (perf, freq) {
            (Some(p), Some(fr)) if fr > 0.0 && p > 0.0 => Some((fr * p / 100.0) as f32),
            _ => None,
        };
        (load, f)
    }
}

const IOCTL_STORAGE_QUERY_PROPERTY_: u32 = 0x002D_1400;
const STORAGE_DEVICE_TEMPERATURE_PROPERTY: u32 = 22;

#[repr(C)]
struct StoragePropertyQuery {
    property_id: u32,
    query_type: u32,
    additional: [u8; 1],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct StorageTemperatureInfo {
    index: u16,
    temperature: i16,
    over_threshold: i16,
    under_threshold: i16,
    over_threshold_changable: u8,
    under_threshold_changable: u8,
    event_generated: u8,
    reserved0: u8,
}

#[repr(C)]
struct StorageTemperatureData {
    version: u32,
    size: u32,
    critical_temperature: i16,
    warning_temperature: i16,
    info_count: u16,
    reserved0: u16,
    info: [StorageTemperatureInfo; 4],
}

/// Disk temperature via IOCTL_STORAGE_QUERY_PROPERTY (StorageDeviceTemperatureProperty).
/// Works without admin and without HWiNFO; many USB bridges report nothing (-> None).
fn disk_temp_ioctl(phys: u32) -> Option<f32> {
    use windows_sys::Win32::Foundation::CloseHandle;
    unsafe {
        let path: Vec<u16> = format!("\\\\.\\PhysicalDrive{}\0", phys).encode_utf16().collect();
        let h = CreateFileW(path.as_ptr(), 0, 3, std::ptr::null(), 3, 0, 0);
        if h == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return None;
        }
        let q = StoragePropertyQuery {
            property_id: STORAGE_DEVICE_TEMPERATURE_PROPERTY,
            query_type: 0,
            additional: [0],
        };
        let mut out: StorageTemperatureData = std::mem::zeroed();
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY_,
            &q as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            &mut out as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<StorageTemperatureData>() as u32,
            &mut ret,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        if ok == 0 || out.info_count == 0 {
            return None;
        }
        let t = out.info[0].temperature;
        if (-40..=150).contains(&t) {
            Some(t as f32)
        } else {
            None
        }
    }
}
