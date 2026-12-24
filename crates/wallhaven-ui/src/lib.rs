mod app;
mod render;
mod theme;

#[cfg(target_os = "linux")]
pub const APP_ID: &str = "wallhaven_rs";
#[cfg(not(target_os = "linux"))]
pub const APP_ID: &str = "cn.com.rustcc";

pub const INSTANCE_ID: &str = "cn.com.rustcc";

pub use app::WallhavenApp;
pub use theme::{appearance, themes};
