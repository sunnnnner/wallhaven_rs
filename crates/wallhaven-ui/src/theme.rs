use cpui::{Appearance, Color, Theme};

use wallhaven_core::ThemeMode;

pub fn themes() -> (Theme, Theme) {
    let mut dark = Theme::dark().with_accent(Color::hex(0x8FB8FF));
    dark.background = Color::hex(0x0B0F16);
    dark.foreground = Color::hex(0xEEF2F7);
    dark.surface = Color::hex(0x131923);
    dark.muted = Color::hex(0x1B2431);
    dark.muted_foreground = Color::hex(0x93A0B4);
    dark.border = Color::hex(0xFFFFFF).alpha(0.08);
    dark.border_strong = Color::hex(0xFFFFFF).alpha(0.20);
    dark.accent = Color::hex(0x8FB8FF);
    dark.accent_hover = Color::hex(0xA9C9FF);
    dark.accent_active = Color::hex(0x75A4F4);
    dark.accent_foreground = Color::hex(0x081A35);
    dark.secondary = Color::hex(0x202A39);
    dark.secondary_foreground = Color::hex(0xE8EEF7);
    dark.shadow = Color::hex(0x000000).alpha(0.48);
    dark.scrim = Color::hex(0x000000).alpha(0.72);
    dark.ring = dark.accent.alpha(0.38);
    dark.selection = dark.accent.alpha(0.28);
    dark.tooltip = Color::hex(0xEEF2F7);
    dark.tooltip_foreground = Color::hex(0x0B0F16);
    dark.radius_sm = 8.0;
    dark.radius = 10.0;
    dark.radius_lg = 16.0;
    dark.control_height_sm = 28.0;
    dark.control_height = 34.0;
    dark.control_height_lg = 40.0;
    dark.row_height = 32.0;

    let mut light = Theme::light().with_accent(Color::hex(0x2F63E8));
    light.background = Color::hex(0xF3F5F9);
    light.foreground = Color::hex(0x142033);
    light.surface = Color::hex(0xFFFFFF);
    light.muted = Color::hex(0xE9EDF4);
    light.muted_foreground = Color::hex(0x637186);
    light.border = Color::hex(0x0F172A).alpha(0.10);
    light.border_strong = Color::hex(0x0F172A).alpha(0.19);
    light.accent = Color::hex(0x2F63E8);
    light.accent_hover = Color::hex(0x2454C9);
    light.accent_active = Color::hex(0x1D45A8);
    light.accent_foreground = Color::hex(0xFFFFFF);
    light.secondary = Color::hex(0xE6EBF3);
    light.secondary_foreground = Color::hex(0x1A2536);
    light.shadow = Color::hex(0x0B1220).alpha(0.10);
    light.scrim = Color::hex(0x000000).alpha(0.45);
    light.ring = light.accent.alpha(0.28);
    light.selection = light.accent.alpha(0.20);
    light.radius_sm = 8.0;
    light.radius = 10.0;
    light.radius_lg = 16.0;
    light.control_height_sm = 28.0;
    light.control_height = 34.0;
    light.control_height_lg = 40.0;
    light.row_height = 32.0;

    (light, dark)
}

pub fn appearance(mode: ThemeMode) -> Appearance {
    match mode {
        ThemeMode::Light => Appearance::Light,
        ThemeMode::Dark => Appearance::Dark,
        ThemeMode::Auto => Appearance::System,
    }
}
