//! HWiNFO shared-memory reader ("Global\\HWiNFO_SENS_SM2").
//! Layout is community-documented (hwisenssm2.h): byte-packed header + sensor array + reading array,
//! strides come from the header. Works for any GPU vendor HWiNFO supports (AMD / NVIDIA / Intel).

use crate::adl::GpuMetrics;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Memory::{MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS};

pub struct HwShm {
    handle: isize,
    base: *const u8,
}

unsafe impl Send for HwShm {}

fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn rd_i64(b: &[u8], o: usize) -> i64 {
    i64::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]])
}

fn rd_f64(b: &[u8], o: usize) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    f64::from_le_bytes(a)
}

fn rd_str(b: &[u8], o: usize, n: usize) -> String {
    let s = &b[o..o + n];
    let e = s.iter().position(|&c| c == 0).unwrap_or(n);
    String::from_utf8_lossy(&s[..e]).trim().to_string()
}

impl HwShm {
    pub fn open() -> Option<HwShm> {
        let name: Vec<u16> = "Global\\HWiNFO_SENS_SM2".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let h = OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr());
            if h == 0 {
                return None;
            }
            let p = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
            if p.Value.is_null() {
                CloseHandle(h);
                return None;
            }
            Some(HwShm { handle: h, base: p.Value as *const u8 })
        }
    }

    fn bytes(&self, off: usize, len: usize) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.base.add(off), len) }
    }

    /// Read GPU metrics from the shared memory snapshot. Returns None if the mapping is stale
    /// (HWiNFO exited / shared memory expired) or no GPU group is found.
    pub fn gpu_metrics(&self) -> Option<GpuMetrics> {
        let hdr = self.bytes(0, 44);
        if &hdr[0..4] != b"HWiS" {
            return None;
        }
        let poll_time = rd_i64(hdr, 0x0C);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if (now - poll_time).abs() > 60 {
            return None; // stale
        }
        let s_off = rd_u32(hdr, 0x14) as usize;
        let s_sz = rd_u32(hdr, 0x18) as usize;
        let s_cnt = (rd_u32(hdr, 0x1C) as usize).min(512);
        let e_off = rd_u32(hdr, 0x20) as usize;
        let e_sz = rd_u32(hdr, 0x24) as usize;
        let e_cnt = (rd_u32(hdr, 0x28) as usize).min(8192);
        if s_sz < 264 || e_sz < 316 {
            return None;
        }

        // GPU sensor groups: names like "GPU [#0]: ..." or "dGPU [#0]: ..."
        let mut is_gpu = vec![false; s_cnt];
        for i in 0..s_cnt {
            let sd = self.bytes(s_off + i * s_sz, s_sz);
            let name = rd_str(sd, 8, 128);
            let nl = name.to_ascii_lowercase();
            if nl.starts_with("gpu") || nl.starts_with("dgpu") {
                is_gpu[i] = true;
            }
        }
        if !is_gpu.iter().any(|&b| b) {
            return None;
        }

        let mut m = GpuMetrics::default();
        let mut n_found = 0;
        for i in 0..e_cnt {
            let e = self.bytes(e_off + i * e_sz, e_sz);
            let sidx = rd_u32(e, 4) as usize;
            if sidx >= s_cnt || !is_gpu[sidx] {
                continue;
            }
            let typ = rd_u32(e, 0);
            let lab = rd_str(e, 12, 128);
            let ll = lab.to_ascii_lowercase();
            let v = rd_f64(e, 0x11C) as f32;
            if lab == "GPU Temperature" {
                m.temp_edge_c = v;
                n_found += 1;
            } else if ll.contains("hot spot") && !ll.contains("max") {
                m.temp_hotspot_c = v;
                n_found += 1;
            } else if ll.contains("memory junction") {
                m.temp_mem_c = v;
                n_found += 1;
            } else if lab == "GPU Clock" {
                m.gfx_clk_mhz = v;
                n_found += 1;
            } else if lab == "GPU Memory Clock" {
                m.mem_clk_mhz = v;
                n_found += 1;
            } else if lab == "GPU Utilization" || lab == "GPU Core Load" {
                m.gfx_activity_pct = v;
                n_found += 1;
            } else if ll.contains("memory controller utilization") {
                m.mem_activity_pct = v;
                n_found += 1;
            } else if lab == "GPU Fan" && typ == 3 {
                m.fan_rpm = v;
                n_found += 1;
            } else if lab == "GPU Fan PWM" {
                m.fan_pct = v;
                n_found += 1;
            } else if lab == "Total Board Power (TBP)" || lab == "GPU Power" {
                m.board_power_w = v;
                n_found += 1;
            } else if ll.contains("core voltage") && typ == 2 {
                m.gfx_voltage_mv = v * 1000.0;
            }
        }
        if n_found == 0 {
            None
        } else {
            Some(m)
        }
    }
}

impl Drop for HwShm {
    fn drop(&mut self) {
        unsafe {
            if !self.base.is_null() {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.base as *mut c_void });
            }
            if self.handle != 0 {
                CloseHandle(self.handle);
            }
        }
    }
}
