mod app;
mod render;
mod theme;

pub const APP_NAME: &str = "流光壁纸";
pub const BRAND_NAME: &str = "流光";

#[cfg(target_os = "linux")]
pub const APP_ID: &str = "liuguang";
#[cfg(not(target_os = "linux"))]
pub const APP_ID: &str = "cn.com.rustcc";

pub const INSTANCE_ID: &str = "cn.com.rustcc";

pub use app::WallhavenApp;
pub use theme::{appearance, themes};
