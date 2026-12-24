use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::{NamingRule, ThemeMode};

fn default_true() -> bool {
    true
}

fn default_thumbnail_size() -> i32 {
    180
}

fn default_sidebar_width() -> i32 {
    320
}

fn default_concurrent_downloads() -> i32 {
    3
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    pub download_path: String,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default = "default_thumbnail_size")]
    pub thumbnail_size: i32,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: i32,
    #[serde(default = "default_true")]
    pub show_resolution: bool,
    #[serde(default)]
    pub show_size: bool,
    #[serde(default)]
    pub show_views: bool,
    #[serde(default)]
    pub naming_rule: NamingRule,
    #[serde(default)]
    pub custom_prefix: String,
    #[serde(default)]
    pub open_folder_after_download: bool,
    #[serde(default = "default_concurrent_downloads")]
    pub concurrent_downloads: i32,
    #[serde(default = "default_true")]
    pub auto_deduplicate: bool,
    #[serde(default = "default_true")]
    pub download_notification: bool,
}

impl Config {
    pub fn normalized(mut self) -> Self {
        self.download_path = self.download_path.trim().to_string();
        self.proxy = self
            .proxy
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        self.custom_prefix = self.custom_prefix.trim().to_string();
        self.thumbnail_size = self.thumbnail_size.clamp(150, 300);
        self.sidebar_width = self.sidebar_width.clamp(250, 500);
        self.concurrent_downloads = self.concurrent_downloads.clamp(1, 10);
        self
    }
}

pub fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("config.toml")
}

pub fn default_download_path() -> String {
    if let Some(path) = dirs::picture_dir() {
        return path.to_string_lossy().into_owned();
    }
    if let Some(path) = dirs::download_dir() {
        return path.to_string_lossy().into_owned();
    }
    dirs::home_dir()
        .map(|path| path.join("Pictures").to_string_lossy().into_owned())
        .unwrap_or_else(|| "./Pictures".to_string())
}

pub fn default_config() -> Config {
    Config {
        download_path: default_download_path(),
        proxy: None,
        theme: ThemeMode::Dark,
        thumbnail_size: default_thumbnail_size(),
        sidebar_width: default_sidebar_width(),
        show_resolution: true,
        show_size: false,
        show_views: false,
        naming_rule: NamingRule::Original,
        custom_prefix: String::new(),
        open_folder_after_download: false,
        concurrent_downloads: default_concurrent_downloads(),
        auto_deduplicate: true,
        download_notification: true,
    }
}

pub fn load() -> Result<Config, String> {
    let path = config_path();
    if !path.exists() {
        let config = default_config();
        save(&config)?;
        return Ok(config);
    }
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("读取配置文件失败: {error}"))?;
    let config: Config =
        toml::from_str(&text).map_err(|error| format!("解析配置文件失败: {error}"))?;
    let config = config.normalized();
    if config.download_path.is_empty() {
        return Err("配置文件中缺少 download_path 字段".into());
    }
    Ok(config)
}

pub fn save(config: &Config) -> Result<(), String> {
    let normalized = config.clone().normalized();
    if normalized.download_path.is_empty() {
        return Err("下载保存路径不能为空".into());
    }
    let config_path = config_path();
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建配置目录失败: {error}"))?;
    }
    std::fs::create_dir_all(&normalized.download_path)
        .map_err(|error| format!("创建下载目录失败: {error}"))?;
    let text = toml::to_string(&normalized).map_err(|error| format!("序列化配置失败: {error}"))?;
    std::fs::write(&config_path, text).map_err(|error| format!("写入配置文件失败: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{default_config, Config};
    use crate::types::ThemeMode;

    #[test]
    fn normalizes_download_path_and_blank_proxy() {
        let mut config = Config {
            download_path: "  /tmp/Wallpapers  ".into(),
            proxy: Some("   ".into()),
            ..default_config()
        };
        config.thumbnail_size = 500;
        config.sidebar_width = 10;
        config.concurrent_downloads = 99;
        let config = config.normalized();
        assert_eq!(config.download_path, "/tmp/Wallpapers");
        assert_eq!(config.proxy, None);
        assert_eq!(config.thumbnail_size, 300);
        assert_eq!(config.sidebar_width, 250);
        assert_eq!(config.concurrent_downloads, 10);
    }

    #[test]
    fn loads_legacy_config_with_defaults_for_new_fields() {
        let config: Config = toml::from_str("download_path = \"/tmp/Wallpapers\"").unwrap();
        let config = config.normalized();
        assert_eq!(config.theme, ThemeMode::Dark);
        assert_eq!(config.thumbnail_size, 180);
        assert_eq!(config.concurrent_downloads, 3);
        assert!(config.show_resolution);
        assert!(config.auto_deduplicate);
        assert!(config.download_notification);
    }
}
