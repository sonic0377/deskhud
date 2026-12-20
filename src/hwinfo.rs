//! HWiNFO SDK (the file shipped as `msvcr120d.dll` next to UsbMonitor.exe).
//! It is not a CRT: it is Martin Malik's HWiNFO32 Client Library (an embedded
//! sensor engine, exports only by ordinal, needs admin rights to work).
//!
//! Verified ordinals (see NOTES.md):
//!   #684 int(i32)        init (pass 64)          -> 0 ok
//!   #515 i32()           total memory MB
//!   #630 i32()           device count
//!   #216 void(i32)       select device
//!   #531 void(i32,char*,i32)    device name
//!   #566 double(i,i,char*,i32)  temperature-ish sensors
//!   #215 double(i,i,char*,i32)  voltage
//!   #448 double(i,i,char*,i32)  current
//!   #579 double(i,i,char*,i32)  power
//!   #573 double(i,i,char*,i32)  clock
//!   #730 double(i,i,char*,i32)  usage
//!   #663 int(i,i,char*,i32)     fan rpm
//!   #139 double(i,i,char*,i,i,char*,i)
/// Locate the HWiNFO SDK dll: look for `msvcr120d.dll` next to the exe, then up to 3
/// parent directories. Returns an empty string when nothing is found.
pub fn default_dll_path() -> String {
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..4 {
            match &dir {
                Some(d) => {
                    let c = d.join("msvcr120d.dll");
                    if c.exists() {
                        return c.to_string_lossy().to_string();
                    }
                    dir = d.parent().map(|p| p.to_path_buf());
                }
                None => break,
            }
        }
    }
    String::new()
}

use std::ffi::c_void;

type FInit = unsafe extern "C" fn(i32) -> i32;
type FMb = unsafe extern "C" fn() -> i32;
type FCount = unsafe extern "C" fn() -> i32;
type FSel = unsafe extern "C" fn(i32);
type FName = unsafe extern "C" fn(i32, *mut u8, i32);
type FValD = unsafe extern "C" fn(i32, i32, *mut u8, i32) -> f64;
type FValI = unsafe extern "C" fn(i32, i32, *mut u8, i32) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(name: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub dev: String,
    pub kind: &'static str,
    pub name: String,
    pub value: f64,
}

pub struct Hwinfo {
    _h: *mut c_void,
    f515: FMb,
    f630: FCount,
    f216: FSel,
    f531: FName,
    f566: FValD,
    f215: FValD,
    f448: FValD,
    f579: FValD,
    f573: FValD,
    f730: FValD,
    f663: FValI,
}

impl Hwinfo {
    pub fn open(dll_path: &str) -> Result<Hwinfo, String> {
        let c = std::ffi::CString::new(dll_path).map_err(|e| e.to_string())?;
        unsafe {
            let h = LoadLibraryA(c.as_ptr() as *const u8);
            if h.is_null() {
                return Err(format!("LoadLibrary({dll_path}) failed"));
            }
            let get = |ord: usize| -> *mut c_void {
                GetProcAddress(h, ord as *const u8)
            };
            let f684: FInit = std::mem::transmute(get(684));
            let r = f684(64);
            if r != 0 {
                return Err(format!("HWiNFO init returned {r} (needs admin?)"));
            }
            Ok(Hwinfo {
                _h: h,
                f515: std::mem::transmute(get(515)),
                f630: std::mem::transmute(get(630)),
                f216: std::mem::transmute(get(216)),
                f531: std::mem::transmute(get(531)),
                f566: std::mem::transmute(get(566)),
                f215: std::mem::transmute(get(215)),
                f448: std::mem::transmute(get(448)),
                f579: std::mem::transmute(get(579)),
                f573: std::mem::transmute(get(573)),
                f730: std::mem::transmute(get(730)),
                f663: std::mem::transmute(get(663)),
            })
        }
    }

    pub fn mem_mb(&self) -> i32 {
        unsafe { (self.f515)() }
    }

    pub fn device_count(&self) -> i32 {
        unsafe { (self.f630)() }
    }

    fn dev_name(&self, d: i32) -> String {
        let mut buf = [0u8; 256];
        unsafe {
            (self.f216)(d);
            (self.f531)(d, buf.as_mut_ptr(), 256);
        }
        cstr(&buf)
    }

    fn read_d(f: FValD, d: i32, j: i32) -> (f64, String) {
        let mut buf = [0u8; 256];
        let v = unsafe { f(d, j, buf.as_mut_ptr(), 256) };
        (v, cstr(&buf))
    }

    fn read_i(f: FValI, d: i32, j: i32) -> (i32, String) {
        let mut buf = [0u8; 256];
        let v = unsafe { f(d, j, buf.as_mut_ptr(), 256) };
        (v, cstr(&buf))
    }

    /// Enumerate every sensor of every device.
    pub fn scan(&self) -> Vec<Reading> {
        let mut out = Vec::new();
        let n = self.device_count();
        for d in 0..n.min(64) {
            let dev = self.dev_name(d);
            let kinds: [(&'static str, FValD); 6] = [
                ("temp", self.f566),
                ("volt", self.f215),
                ("curr", self.f448),
                ("power", self.f579),
                ("clock", self.f573),
                ("usage", self.f730),
            ];
            for (kind, f) in kinds {
                for j in 0..24 {
                    let (v, name) = Self::read_d(f, d, j);
                    if name.is_empty() {
                        continue; // indices have gaps (e.g. GPU power starts at j=1)
                    }
                    out.push(Reading { dev: dev.clone(), kind, name, value: v });
                }
            }
            for j in 0..24 {
                let (v, name) = Self::read_i(self.f663, d, j);
                if name.is_empty() {
                    continue;
                }
                out.push(Reading { dev: dev.clone(), kind: "fan", name, value: v as f64 });
            }
        }
        out
    }

    pub fn select(&self, d: i32) {
        unsafe { (self.f216)(d); }
    }

    /// Debug: enumerate one kind for a device without stopping at empty names.
    pub fn probe_kind(&self, kind: &str, d: i32, n: i32) -> Vec<(i32, String, f64)> {
        let f: FValD = match kind {
            "temp" => self.f566,
            "volt" => self.f215,
            "curr" => self.f448,
            "power" => self.f579,
            "clock" => self.f573,
            "usage" => self.f730,
            _ => return Vec::new(),
        };
        let mut v = Vec::new();
        for j in 0..n {
            let (val, name) = Self::read_d(f, d, j);
            if !name.is_empty() {
                v.push((j, name, val));
            }
        }
        v
    }

    /// Debug: call the power reader for every index of a device without stopping at empty names.
    pub fn probe_power(&self, d: i32, n: i32) -> Vec<(i32, String, f64)> {
        let mut v = Vec::new();
        for j in 0..n {
            let (val, name) = Self::read_d(self.f579, d, j);
            if !name.is_empty() || val != 0.0 {
                v.push((j, name, val));
            }
        }
        v
    }

    /// Convenience: find a sensor by (kind substring, name substring).
    pub fn find<'a>(&'a self, list: &'a [Reading], kind: &str, name: &str) -> Option<&'a Reading> {
        list.iter().find(|r| r.kind == kind && r.name.contains(name))
    }
}

fn cstr(buf: &[u8]) -> String {
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}
