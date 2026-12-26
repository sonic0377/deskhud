// Theme model, matching the JSON produced by the `themedump` converter.

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FontCfg {
    pub name: String,
    pub size: i32,
    pub color: [u8; 4],
    pub offset_x: i32,
    pub offset_y: i32,
    pub interval: i32,
    #[serde(rename = "W")]
    pub w: i32,
    #[serde(rename = "H")]
    pub h: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemProps {
    pub enabled: bool,
    pub value_str: Option<String>,
    pub is_long_str: bool,
    pub item_name: String,
    pub str_len: i32,
    pub cn_name: Option<String>,
    pub pos_x: i32,
    pub pos_y: i32,
    pub flash_data_offset: i32,
    pub interval_all: i32,
    pub font: Option<FontCfg>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TGroup {
    pub enabled: bool,
    pub group_name: String,
    pub back_img: Option<String>,
    pub base_x: i32,
    pub base_y: i32,
    pub item_list: Vec<ItemProps>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TBar {
    pub display_len: i32,
    pub cur_len: i32,
    pub step_width: i32,
    pub length: i32,
    pub height: i32,
    pub front_data: Option<String>,
    pub back_data: Option<String>,
    pub back_img_data: Option<Vec<Option<String>>>,
    pub back_color: [u8; 4],
    pub front_color: [u8; 4],
    #[serde(flatten)]
    pub item: ItemProps,
    /// When true the bar ignores the stored textures and derives an accent colour
    /// from the current background (solid fill + 1px frame), so it looks good on any theme.
    #[serde(default)]
    pub auto_color: bool,
    /// Vertical bar: `length` is the pixel height, `height` the thickness;
    /// filled bottom-up using frontColor on backColor (no textures needed).
    #[serde(default)]
    pub vertical: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TArch {
    pub start_per: i32,
    /// arc sweep in percent of a full circle (default 0 = 100 = full ring)
    pub sweep_per: i32,
    pub use_internal: bool,
    pub offset_x: i32,
    pub offset_y: i32,
    pub arch_r: i32,
    pub arch_width: f32,
    pub bar_type: i32,
    pub cur_per: i32,
    pub display_per: i32,
    pub back_arch_color: [u8; 4],
    pub front_arch_color: [u8; 4],
    pub data_len: i32,
    pub data_len_array: Option<String>,
    pub arch_data: Option<String>,
    pub cur_flash_pos: i32,
    #[serde(flatten)]
    pub item: ItemProps,
}


/// History line-graph element (inspired by turing-smart-screen-python's LINE_GRAPH).
/// Plots the last `samples` values of a numeric metric (`itemName`, e.g. CpuLoad / GpuLoad).
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TGraph {
    pub enabled: bool,
    pub item_name: String,
    pub pos_x: i32,
    pub pos_y: i32,
    pub width: i32,
    pub height: i32,
    /// number of history points to keep (default 60)
    pub samples: i32,
    /// fixed full-scale value; <= 0 means 100
    pub max_value: f32,
    /// line thickness in pixels (default 1)
    pub line_width: i32,
    pub color: [u8; 4],
    /// optional background fill; alpha 0 = transparent
    pub back_color: [u8; 4],
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Theme {
    pub name: String,
    pub is_lanscape: bool,
    pub device_index: i32,
    pub user_info_cnt: i32,
    pub bar_type: i32,
    pub bar_front_index: i32,
    pub bar_back_index: i32,
    pub bar_front_color: [u8; 4],
    pub bar_back_color: [u8; 4],
    pub enbale_osd_with_font_back: bool,
    pub use_osd_with_font_back: bool,
    pub need_reresh_arch: bool,
    pub osd_img: Option<String>,
    pub back_img: Option<String>,
    pub osd_with_font_back: Option<String>,
    #[serde(default)]
    pub tip_list: Vec<serde_json::Value>,
    pub group_list: Vec<TGroup>,
    pub bar_list: Vec<TBar>,
    pub arch_list: Vec<TArch>,
    #[serde(default)]
    pub graph_list: Vec<TGraph>,
}

impl Theme {
    pub fn load(path: &std::path::Path) -> Result<Theme, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("read theme.json: {e}"))?;
        let s = s.trim_start_matches('\u{feff}');
        serde_json::from_str(s).map_err(|e| format!("parse theme.json: {e}"))
    }
}
