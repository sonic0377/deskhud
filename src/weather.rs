//! Weather via Open-Meteo (no API key). Fetches every 30 minutes in a background thread and
//! formats the text like the original: "  晴  北风3级  25℃".

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// (name, lat, lon) for the settings city picker.
pub const CITIES: &[(&str, f64, f64)] = &[
    ("北京", 39.9042, 116.4074),
    ("上海", 31.2304, 121.4737),
    ("天津", 39.3434, 117.3616),
    ("重庆", 29.5630, 106.5516),
    ("广州", 23.1291, 113.2644),
    ("深圳", 22.5431, 114.0579),
    ("杭州", 30.2741, 120.1551),
    ("宁波", 29.8683, 121.5440),
    ("温州", 27.9938, 120.6994),
    ("金华", 29.0792, 119.6474),
    ("南京", 32.0603, 118.7969),
    ("苏州", 31.2989, 120.5853),
    ("无锡", 31.4912, 120.3119),
    ("合肥", 31.8206, 117.2272),
    ("福州", 26.0745, 119.2965),
    ("厦门", 24.4798, 118.0894),
    ("南昌", 28.6820, 115.8579),
    ("济南", 36.6512, 117.1201),
    ("青岛", 36.0671, 120.3826),
    ("郑州", 34.7466, 113.6254),
    ("武汉", 30.5928, 114.3055),
    ("长沙", 28.2282, 112.9388),
    ("南宁", 22.8170, 108.3665),
    ("海口", 20.0440, 110.1999),
    ("成都", 30.5728, 104.0668),
    ("贵阳", 26.6470, 106.6302),
    ("昆明", 25.0389, 102.7183),
    ("拉萨", 29.6520, 91.1721),
    ("西安", 34.3416, 108.9398),
    ("兰州", 36.0611, 103.8343),
    ("西宁", 36.6171, 101.7782),
    ("银川", 38.4872, 106.2309),
    ("呼和浩特", 40.8424, 111.7499),
    ("太原", 37.8706, 112.5489),
    ("石家庄", 38.0428, 114.5149),
    ("沈阳", 41.8057, 123.4315),
    ("大连", 38.9140, 121.6147),
    ("长春", 43.8171, 125.3235),
    ("哈尔滨", 45.8038, 126.5349),
    ("乌鲁木齐", 43.8256, 87.6168),
    ("香港", 22.3193, 114.1694),
    ("台北", 25.0330, 121.5654),
    ("澳门", 22.1987, 113.5439),
];

static LOC: Mutex<(f64, f64)> = Mutex::new((29.0792, 119.6474));
static DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Change the weather location (called on startup and when settings are saved).
pub fn set_location(lat: f64, lon: f64) {
    if lat == 0.0 && lon == 0.0 {
        return;
    }
    let mut l = LOC.lock().unwrap();
    if (l.0 - lat).abs() > 1e-6 || (l.1 - lon).abs() > 1e-6 {
        *l = (lat, lon);
        DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

static TEXT: Mutex<String> = Mutex::new(String::new());
static CODE: AtomicI64 = AtomicI64::new(0);

/// Last fetched WMO weather code (0 = clear, 2 = partly cloudy, 3 = overcast, 45/48 fog,
/// 51..57 drizzle, 61..67/80..82 rain, 71..77/85/86 snow, 95..99 thunder).
pub fn code() -> i64 {
    CODE.load(Ordering::Relaxed)
}

pub fn value() -> String {
    TEXT.lock().unwrap().clone()
}

pub fn spawn() {
    std::thread::spawn(|| {
        let mut last = std::time::Instant::now() - Duration::from_secs(3600);
        loop {
            let due = DIRTY.swap(false, std::sync::atomic::Ordering::SeqCst)
                || last.elapsed().as_secs() >= 1800;
            if due {
                match fetch() {
                    Ok(t) => {
                        if !t.is_empty() {
                            *TEXT.lock().unwrap() = t;
                        }
                    }
                    Err(e) => {
                        let _ = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open("weather_log.txt")
                            .and_then(|mut f| {
                                use std::io::Write;
                                writeln!(f, "weather err: {e}")
                            });
                    }
                }
                last = std::time::Instant::now();
            }
            std::thread::sleep(Duration::from_secs(15));
        }
    });
}

fn wmo_text(code: i64) -> &'static str {
    match code {
        0 => "晴",
        1 => "晴间多云",
        2 => "多云",
        3 => "阴",
        45 | 48 => "雾",
        51 | 53 | 55 => "毛毛雨",
        56 | 57 => "冻雨",
        61 => "小雨",
        63 => "中雨",
        65 => "大雨",
        66 | 67 => "冻雨",
        71 => "小雪",
        73 => "中雪",
        75 => "大雪",
        77 => "雪粒",
        80 | 81 => "阵雨",
        82 => "暴雨",
        85 | 86 => "阵雪",
        95 => "雷阵雨",
        96 | 99 => "雷阵雨伴冰雹",
        _ => "多云",
    }
}

fn wind_dir(deg: f64) -> &'static str {
    const NAMES: [&str; 8] = ["北风", "东北风", "东风", "东南风", "南风", "西南风", "西风", "西北风"];
    let idx = (((deg + 22.5) / 45.0).floor() as usize) % 8;
    NAMES[idx]
}

fn beaufort(kmh: f64) -> i64 {
    const T: [f64; 12] = [1.0, 6.0, 12.0, 20.0, 29.0, 39.0, 50.0, 62.0, 75.0, 89.0, 103.0, 118.0];
    let mut lvl = 0;
    for x in T {
        if kmh >= x {
            lvl += 1;
        }
    }
    lvl
}

pub fn fetch_now() -> Result<String, String> {
    fetch()
}

fn fetch() -> Result<String, String> {
    let (lat, lon) = *LOC.lock().unwrap();
    let url = format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code,wind_speed_10m,wind_direction_10m&wind_speed_unit=kmh&timezone=Asia%2FShanghai");
    let resp = ureq::get(&url)
        .timeout(Duration::from_secs(12))
        .call()
        .map_err(|e| e.to_string())?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let cur = &v["current"];
    let temp = cur["temperature_2m"].as_f64().ok_or("no temperature_2m")?;
    let code = cur["weather_code"].as_i64().unwrap_or(0);
    CODE.store(code, Ordering::Relaxed);
    let ws = cur["wind_speed_10m"].as_f64().unwrap_or(0.0);
    let wd = cur["wind_direction_10m"].as_f64().unwrap_or(0.0);
    let desc = wmo_text(code);
    let wind = format!("{}{}级", wind_dir(wd), beaufort(ws));
    Ok(format!("{:>3} {:>6}  {:.0}℃", desc, wind, temp))
}
