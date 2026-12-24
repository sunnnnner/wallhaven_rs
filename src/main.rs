#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cpui::{Bitmap, Locale, Options};
use wallhaven_ui::WallhavenApp;

fn main() -> Result<(), cpui::Error> {
    let config = wallhaven_core::config::load().unwrap_or_else(|error| {
        eprintln!("加载配置失败，使用默认配置: {error}");
        wallhaven_core::config::default_config()
    });
    let (light, dark) = wallhaven_ui::themes();
    let mut options = Options::new("Wallhaven")
        .size(1280, 820)
        .min_size(720, 560)
        .appearance(wallhaven_ui::appearance(config.theme))
        .themes(light, dark)
        .locale(Locale::zh_cn())
        .app_id("cn.com.rustcc");
    if let Ok(icon) = Bitmap::from_png(include_bytes!("../assets/icons/128x128.png")) {
        options = options.icon(icon);
    }
    cpui::run(options, WallhavenApp::new(config))
}
