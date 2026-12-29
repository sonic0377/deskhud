use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub city_name: String,
    pub city_weather_code: String,
    pub theme_index: i32,
    pub blk_value: i32,
    pub no_update: bool,
    pub invert_lcd: bool,
    pub rotation: i32,
    pub device_index: i32,
    pub mirror_mode: bool,
    pub netcard_name: String,
    pub netcard_index: i32,
    pub auto_run: bool,
    pub is_un_read_hard_disk: bool,
    pub bar_save_offset: i32,
    pub custom_color: Vec<i64>,
    pub cpu_temp_sensor_sub_name: String,
    pub cpu_fan_sensor_sub_name: String,
    pub cpu_pump_sensor_sub_name: String,
    pub used_aida_cpu: bool,
    pub used_aida_gpu: bool,
    pub used_aida_hdd: bool,
    pub gpu_mem_name: String,
    pub gpu_name: String,
    pub partion_name: String,
    pub hdd_index: i32,
    pub fah_temp: bool,
    pub port: String,
    pub weather_lat: f64,
    pub weather_lon: f64,
    /// "bytes" (KiB/MiB) or "bits" (Kb/Mb) network rate display.
    pub net_unit_mode: String,
    /// 12-hour clock display ("3:04") instead of 24-hour ("15:04").
    pub time_12h: bool,
    /// Extra motherboard fan sensors mapped to SYS #1..#N.
    pub fan_case_sensor_sub_names: Vec<String>,
}

impl AppConfig {
    pub fn load(p: &Path) -> Result<AppConfig, String> {
        let s = std::fs::read_to_string(p).map_err(|e| format!("read config: {e}"))?;
        let s = s.trim_start_matches('\u{feff}');
        serde_json::from_str(s).map_err(|e| format!("parse config: {e}"))
    }
}
