use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, BorrowAppContext as _, Hsla, SharedString, Window, px, rgb};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTheme {
    pub name: String,
    pub is_dark: bool,
    pub background: String,
    pub sidebar: String,
    pub surface: String,
    pub border: String,
    pub foreground: String,
    pub muted_foreground: String,
    pub accent: String,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self {
            name: "My Custom Theme".to_string(),
            is_dark: true,
            background: "#1E1E1E".to_string(),
            sidebar: "#171717".to_string(),
            surface: "#252525".to_string(),
            border: "#2E2E2E".to_string(),
            foreground: "#E5E5E5".to_string(),
            muted_foreground: "#909090".to_string(),
            accent: "#60A5FA".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePreset {
    pub id: &'static str,
    pub name: &'static str,
    pub is_dark: bool,
    pub background: u32,
    pub sidebar: u32,
    pub title_bar: u32,
    pub tab_bar: u32,
    pub surface: u32,
    pub border: u32,
    pub foreground: u32,
    pub muted_foreground: u32,
    pub accent: u32,
}

pub const THEME_PRESETS: &[ThemePreset] = &[
    ThemePreset {
        id: "editorial-light",
        name: "Editorial Light",
        is_dark: false,
        background: 0xffffff,
        sidebar: 0xf3f4f6,
        title_bar: 0xf8f8fa,
        tab_bar: 0xf4f4f6,
        surface: 0xe5e7eb,
        border: 0xe4e5ea,
        foreground: 0x18181b,
        muted_foreground: 0x71717a,
        accent: 0x2563eb,
    },
    ThemePreset {
        id: "warm-sepia",
        name: "Warm Paper",
        is_dark: false,
        background: 0xfbf7ee,
        sidebar: 0xf3ede0,
        title_bar: 0xf7f2e7,
        tab_bar: 0xf3ede0,
        surface: 0xe7dfd0,
        border: 0xe3dac8,
        foreground: 0x2c241b,
        muted_foreground: 0x786b59,
        accent: 0xb45309,
    },
    ThemePreset {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        is_dark: false,
        background: 0xeff1f5,
        sidebar: 0xe6e9ef,
        title_bar: 0xeceff4,
        tab_bar: 0xe6e9ef,
        surface: 0xdce0e8,
        border: 0xccd0da,
        foreground: 0x4c4f69,
        muted_foreground: 0x6c6f85,
        accent: 0x1e66f5,
    },
    ThemePreset {
        id: "charcoal-grey",
        name: "Charcoal Grey",
        is_dark: true,
        background: 0x1e1e1e,
        sidebar: 0x171717,
        title_bar: 0x161616,
        tab_bar: 0x181818,
        surface: 0x272727,
        border: 0x2e2e2e,
        foreground: 0xe5e5e5,
        muted_foreground: 0x909090,
        accent: 0x3b82f6,
    },
    ThemePreset {
        id: "nord",
        name: "Nord",
        is_dark: true,
        background: 0x2e3440,
        sidebar: 0x272c36,
        title_bar: 0x242933,
        tab_bar: 0x272c36,
        surface: 0x3b4252,
        border: 0x434c5e,
        foreground: 0xeceff4,
        muted_foreground: 0xa3be8c,
        accent: 0x88c0d0,
    },
    ThemePreset {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        is_dark: true,
        background: 0x1e1e2e,
        sidebar: 0x181825,
        title_bar: 0x151521,
        tab_bar: 0x181825,
        surface: 0x313244,
        border: 0x3b3d52,
        foreground: 0xcdd6f4,
        muted_foreground: 0xa6adc8,
        accent: 0x89b4fa,
    },
    ThemePreset {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        is_dark: true,
        background: 0x282828,
        sidebar: 0x1d2021,
        title_bar: 0x1b1d1e,
        tab_bar: 0x212121,
        surface: 0x3c3836,
        border: 0x45403d,
        foreground: 0xebdbb2,
        muted_foreground: 0xa89984,
        accent: 0xd79921,
    },
    ThemePreset {
        id: "dracula",
        name: "Dracula",
        is_dark: true,
        background: 0x282a36,
        sidebar: 0x21222c,
        title_bar: 0x1e1f29,
        tab_bar: 0x21222c,
        surface: 0x383a4a,
        border: 0x44475a,
        foreground: 0xf8f8f2,
        muted_foreground: 0x9aa5ce,
        accent: 0xbd93f9,
    },
    ThemePreset {
        id: "tokyo-night",
        name: "Tokyo Night",
        is_dark: true,
        background: 0x1a1b26,
        sidebar: 0x16161e,
        title_bar: 0x13141c,
        tab_bar: 0x16161e,
        surface: 0x24283b,
        border: 0x2f3549,
        foreground: 0xc0caf5,
        muted_foreground: 0x7aa2f7,
        accent: 0x7aa2f7,
    },
];

pub const ACCENT_SWATCHES: &[(&str, &str)] = &[
    ("Blue", "#2563EB"),
    ("Indigo", "#6366F1"),
    ("Violet", "#8B5CF6"),
    ("Rose", "#E11D48"),
    ("Amber", "#D97706"),
    ("Emerald", "#10B981"),
    ("Teal", "#0D9488"),
    ("Silver", "#D4D4D4"),
];

pub fn parse_hex_rgb(input: &str) -> Option<u32> {
    let trimmed = input.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return None;
    }
    u32::from_str_radix(trimmed, 16).ok()
}

pub fn hex_color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn contrasting_fg(hex: u32) -> u32 {
    let r = ((hex >> 16) & 0xff) as f32;
    let g = ((hex >> 8) & 0xff) as f32;
    let b = (hex & 0xff) as f32;
    let lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    if lum > 0.62 { 0x171717 } else { 0xffffff }
}

fn shift_hex(hex: u32, delta: i32) -> u32 {
    let clamp = |v: i32| v.clamp(0, 255) as u32;
    let r = clamp(((hex >> 16) & 0xff) as i32 + delta);
    let g = clamp(((hex >> 8) & 0xff) as i32 + delta);
    let b = clamp((hex & 0xff) as i32 + delta);
    (r << 16) | (g << 8) | b
}

pub fn find_preset(id: &str) -> &'static ThemePreset {
    THEME_PRESETS
        .iter()
        .find(|p| p.id == id)
        .unwrap_or(&THEME_PRESETS[0])
}

#[derive(Debug, Clone)]
pub struct ResolvedPalette {
    pub is_dark: bool,
    pub background: u32,
    pub sidebar: u32,
    pub title_bar: u32,
    pub tab_bar: u32,
    pub surface: u32,
    pub border: u32,
    pub foreground: u32,
    pub muted_foreground: u32,
    pub accent: u32,
}

pub fn resolve_palette(
    preset_id: &str,
    custom_accent: Option<&str>,
    custom_theme: Option<&CustomTheme>,
) -> ResolvedPalette {
    let mut palette = if let Some(ct) = custom_theme {
        let bg = parse_hex_rgb(&ct.background).unwrap_or(if ct.is_dark { 0x1e1e1e } else { 0xffffff });
        let sb = parse_hex_rgb(&ct.sidebar).unwrap_or(shift_hex(bg, if ct.is_dark { -7 } else { -12 }));
        let sf = parse_hex_rgb(&ct.surface).unwrap_or(shift_hex(bg, if ct.is_dark { 10 } else { -20 }));
        let br = parse_hex_rgb(&ct.border).unwrap_or(shift_hex(bg, if ct.is_dark { 18 } else { -26 }));
        let fg = parse_hex_rgb(&ct.foreground).unwrap_or(if ct.is_dark { 0xe5e5e5 } else { 0x18181b });
        let mf = parse_hex_rgb(&ct.muted_foreground).unwrap_or(if ct.is_dark { 0x909090 } else { 0x71717a });
        let ac = parse_hex_rgb(&ct.accent).unwrap_or(0x2563eb);
        ResolvedPalette {
            is_dark: ct.is_dark,
            background: bg,
            sidebar: sb,
            title_bar: shift_hex(sb, if ct.is_dark { -2 } else { 4 }),
            tab_bar: sb,
            surface: sf,
            border: br,
            foreground: fg,
            muted_foreground: mf,
            accent: ac,
        }
    } else {
        let p = find_preset(preset_id);
        ResolvedPalette {
            is_dark: p.is_dark,
            background: p.background,
            sidebar: p.sidebar,
            title_bar: p.title_bar,
            tab_bar: p.tab_bar,
            surface: p.surface,
            border: p.border,
            foreground: p.foreground,
            muted_foreground: p.muted_foreground,
            accent: p.accent,
        }
    };

    if let Some(hex_str) = custom_accent
        && let Some(ac) = parse_hex_rgb(hex_str)
    {
        palette.accent = ac;
    }

    palette
}

pub fn apply_resolved_theme(
    palette: &ResolvedPalette,
    mono_font_override: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let target = if palette.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(target, Some(window), cx);

    Theme::update(cx, |theme| {
        if let Some(mono) = mono_font_override {
            theme.mono_font_family = mono;
        }
        theme.radius = px(6.);
        theme.radius_lg = px(8.);
        theme.window_radius = px(8.);

        let accent_fg = contrasting_fg(palette.accent);
        let accent_hover = shift_hex(palette.accent, if palette.is_dark { 14 } else { -14 });
        let hover_surface = shift_hex(palette.surface, if palette.is_dark { 10 } else { -8 });

        theme.colors.background = hex_color(palette.background);
        theme.colors.foreground = hex_color(palette.foreground);
        theme.colors.muted = hex_color(palette.tab_bar);
        theme.colors.muted_foreground = hex_color(palette.muted_foreground);
        theme.colors.border = hex_color(palette.border);
        theme.colors.window_border = hex_color(shift_hex(
            palette.border,
            if palette.is_dark { 12 } else { -14 },
        ));
        theme.colors.title_bar = hex_color(palette.title_bar);
        theme.colors.title_bar_border = hex_color(palette.border);
        theme.colors.tab_bar = hex_color(palette.tab_bar);
        theme.colors.tab = hex_color(palette.tab_bar);
        theme.colors.tab_foreground = hex_color(palette.muted_foreground);
        theme.colors.tab_active = hex_color(palette.background);
        theme.colors.tab_active_foreground = hex_color(palette.foreground);
        theme.colors.sidebar = hex_color(palette.sidebar);
        theme.colors.sidebar_foreground = hex_color(palette.foreground);
        theme.colors.sidebar_border = hex_color(palette.border);
        theme.colors.sidebar_accent = hex_color(palette.surface);
        theme.colors.sidebar_accent_foreground = hex_color(palette.foreground);
        theme.colors.secondary = hex_color(palette.surface);
        theme.colors.secondary_hover = hex_color(hover_surface);
        theme.colors.secondary_foreground = hex_color(palette.foreground);
        theme.colors.accent = hex_color(palette.surface);
        theme.colors.accent_foreground = hex_color(palette.foreground);
        theme.colors.primary = hex_color(palette.accent);
        theme.colors.primary_hover = hex_color(accent_hover);
        theme.colors.primary_foreground = hex_color(accent_fg);
        theme.colors.ring = hex_color(palette.accent).opacity(0.55);
        theme.colors.slider_bar = hex_color(palette.accent);
        theme.colors.slider_thumb = hex_color(if palette.is_dark {
            palette.foreground
        } else {
            0xffffff
        });
        theme.tokens.slider_bar = theme.colors.slider_bar.into();
        theme.tokens.slider_thumb = theme.colors.slider_thumb.into();
        theme.colors.scrollbar_thumb = hex_color(palette.muted_foreground).opacity(0.28);
        theme.colors.scrollbar_thumb_hover = hex_color(palette.muted_foreground).opacity(0.65);
        if palette.is_dark {
            if accent_fg == 0x18181b {
                theme.colors.switch = hex_color(0x6b7280);
                theme.colors.switch_thumb = hex_color(0x18181b);
            } else {
                theme.colors.switch = hex_color(shift_hex(palette.surface, 22));
                theme.colors.switch_thumb = hex_color(0xf5f5f5);
            }
        } else if accent_fg == 0x18181b {
            theme.colors.switch = hex_color(0xa1a1aa);
            theme.colors.switch_thumb = hex_color(0x18181b);
        }
    });

    Theme::set_scrollbar_mode(ScrollbarMode::Scrolling, cx);

    if cx.has_global::<gpui_kit::base::Theme>() {
        cx.update_global::<gpui_kit::base::Theme, _>(|base_theme, _| {
            let fast_motion = base_theme
                .scrollbar
                .motion()
                .with_idle(Duration::from_millis(650))
                .with_enter(Duration::from_millis(120))
                .with_exit(Duration::from_millis(220));
            base_theme.scrollbar = base_theme
                .scrollbar
                .clone()
                .with_mode(gpui_kit::base::ScrollbarMode::Scrolling)
                .with_motion(fast_motion);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parser_handles_hash_and_invalid_inputs() {
        assert_eq!(parse_hex_rgb("#2563EB"), Some(0x2563eb));
        assert_eq!(parse_hex_rgb("1e1e1e"), Some(0x1e1e1e));
        assert_eq!(parse_hex_rgb("#fff"), None);
        assert_eq!(parse_hex_rgb("zzzzzz"), None);
    }

    #[test]
    fn resolve_palette_applies_custom_accent_override() {
        let p = resolve_palette("charcoal-grey", Some("#E11D48"), None);
        assert!(p.is_dark);
        assert_eq!(p.background, 0x1e1e1e);
        assert_eq!(p.accent, 0xe11d48);
    }
}
