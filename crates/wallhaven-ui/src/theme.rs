use cpui::{Appearance, Color, Theme};

use wallhaven_core::ThemeMode;

pub fn themes() -> (Theme, Theme) {
    let mut dark = Theme::dark()
        .with_accent(Color::hex(0xA8C7FA))
        .with_radius(12.0);
    dark.background = Color::hex(0x10131A);
    dark.foreground = Color::hex(0xE2E2E9);
    dark.surface = Color::hex(0x1C2028);
    dark.muted = Color::hex(0x222630);
    dark.muted_foreground = Color::hex(0x9A9DA8);
    dark.border = Color::hex(0xFFFFFF).alpha(0.10);
    dark.border_strong = Color::hex(0xFFFFFF).alpha(0.22);
    dark.accent = Color::hex(0xA8C7FA);
    dark.accent_hover = Color::hex(0xC2E7FF);
    dark.accent_active = Color::hex(0x8AB4F8);
    dark.accent_foreground = Color::hex(0x062E6F);
    dark.secondary = Color::hex(0x292E3A);
    dark.secondary_foreground = Color::hex(0xE2E2E9);
    dark.radius_sm = 8.0;
    dark.radius = 12.0;
    dark.radius_lg = 16.0;

    let mut light = Theme::light()
        .with_accent(Color::hex(0x2563EB))
        .with_radius(12.0);
    light.background = Color::hex(0xF6F8FC);
    light.surface = Color::hex(0xFFFFFF);
    light.muted = Color::hex(0xEEF2F8);
    light.muted_foreground = Color::hex(0x687080);
    light.border = Color::hex(0x101828).alpha(0.12);
    light.radius_sm = 8.0;
    light.radius = 12.0;
    light.radius_lg = 16.0;

    (light, dark)
}

pub fn appearance(mode: ThemeMode) -> Appearance {
    match mode {
        ThemeMode::Light => Appearance::Light,
        ThemeMode::Dark => Appearance::Dark,
        ThemeMode::Auto => Appearance::System,
    }
}
