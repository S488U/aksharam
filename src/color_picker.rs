use crate::setting_slider::SettingSlider;
use crate::themes::{ACCENT_SWATCHES, hex_color, parse_hex_rgb};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::{
    AnyElement, App, ClipboardItem, ElementId, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled, Window, anchored,
    deferred, div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFieldId {
    Accent,
    Bg,
    Sidebar,
    Surface,
    Border,
    Fg,
    Muted,
    CtAccent,
}

/// Thoughtful 3 × 8 quick-tone palette (Neutrals, Warm Papers, Cool/Vibrant Shades)
/// paired directly below the live HSL sliders for one unified, jump-free picker.
pub const QUICK_TONES: &[[u32; 8]] = &[
    // Neutrals & Charcoal
    [0xFFFFFF, 0xF3F4F6, 0xD4D4D8, 0xA1A1AA, 0x71717A, 0x3F3F46, 0x252525, 0x171717],
    // Warm Paper & Earth
    [0xFBF7EE, 0xEFE6D5, 0xD6C7AE, 0xB8A68E, 0x8C7B65, 0x5C5248, 0x3C3836, 0x282828],
    // Balanced Theme Accents & Soft Tints
    [0xFCA5A5, 0xF59E0B, 0x34D399, 0x2DD4BF, 0x38BDF8, 0x60A5FA, 0xA78BFA, 0xF472B6],
];

/// Converts an `0xRRGGBB` integer to uppercase `#RRGGBB`.
pub fn format_hex_rgb(hex: u32) -> String {
    format!("#{:06X}", hex & 0xFF_FFFF)
}

/// Returns crisp dark or light foreground hex matching the background luminance.
pub fn contrasting_text_hex(bg_hex: u32) -> u32 {
    let r = ((bg_hex >> 16) & 0xFF) as f32;
    let g = ((bg_hex >> 8) & 0xFF) as f32;
    let b = (bg_hex & 0xFF) as f32;
    let lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
    if lum > 0.62 { 0x171717 } else { 0xFFFFFF }
}

/// Converts an `0xRRGGBB` integer to `(h: 0..=360, s: 0..=1, l: 0..=1)`.
pub fn rgb_to_hsl(hex: u32) -> (f32, f32, f32) {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d.abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f32::EPSILON {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if (max - g).abs() < f32::EPSILON {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Converts `(h: 0..=360, s: 0..=1, l: 0..=1)` to an `0xRRGGBB` integer.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> u32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s <= f32::EPSILON {
        let v = (l * 255.0).round() as u32;
        return (v << 16) | (v << 8) | v;
    }
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c * 0.5;
    let r = ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 16) | (g << 8) | b
}

/// Renders a unified, modern, Aksharam-native color picker trigger and popover.
///
/// Design goals:
/// - Single cohesive view (no jumping tabs): Live preview header → rounded HSL sliders → curated swatches.
/// - Matches the active theme surface (`theme.background` / `theme.sidebar` / `theme.border`).
/// - Hand cursor on every interactive element, instant 1-frame open/close, and `POPUP_PRIORITY` layering.
#[allow(clippy::too_many_arguments)]
pub fn render_color_picker_trigger(
    id: impl Into<ElementId>,
    title: &'static str,
    current_hex: &str,
    fallback_hex: u32,
    is_open: bool,
    hue_slider: &Entity<SliderState>,
    sat_slider: &Entity<SliderState>,
    light_slider: &Entity<SliderState>,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    on_pick: impl Fn(String, bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let active_rgb = parse_hex_rgb(current_hex).unwrap_or(fallback_hex);
    let display_hex = format_hex_rgb(active_rgb);
    let on_pick_shared = std::rc::Rc::new(on_pick);
    let on_close_shared = std::rc::Rc::new(on_close);
    let id = id.into();

    div()
        .relative()
        .flex_shrink_0()
        .child(
            div()
                .id(id)
                .size(px(26.))
                .rounded(px(6.))
                .bg(hex_color(active_rgb))
                .border_1()
                .border_color(if is_open {
                    theme.primary
                } else {
                    theme.border
                })
                .cursor_pointer()
                .hover(|s| s.border_color(theme.foreground.opacity(0.7)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on_toggle(window, cx);
                }),
        )
        .when(is_open, |this| {
            let on_close_out = on_close_shared.clone();
            let on_close_x = on_close_shared.clone();
            let on_close_done = on_close_shared.clone();
            let copy_hex = display_hex.clone();
            let (h, s, l) = rgb_to_hsl(active_rgb);
            let vivid_rgb = hsl_to_rgb(h, 1.0, 0.5);
            let sat_lo = hsl_to_rgb(h, 0.0, l);
            let sat_hi = hsl_to_rgb(h, 1.0, l);
            let preview_fg = contrasting_text_hex(active_rgb);
            let r = (active_rgb >> 16) & 0xFF;
            let g = (active_rgb >> 8) & 0xFF;
            let b = active_rgb & 0xFF;
            let rgb_label = format!("rgb({r}, {g}, {b})");

            // Apply explicit end-cap rounding directly to gradient quads (GPUI clips
            // child linear gradients reliably when the radii live on the gradient divs).
            let hue_segments: [(u32, u32); 6] = [
                (0xFF0000, 0xFFFF00),
                (0xFFFF00, 0x00FF00),
                (0x00FF00, 0x00FFFF),
                (0x00FFFF, 0x0000FF),
                (0x0000FF, 0xFF00FF),
                (0xFF00FF, 0xFF0000),
            ];
            let track_h = px(10.);
            let cap_r = px(5.);

            let hue_track = h_flex()
                .w_full()
                .h(track_h)
                .children(hue_segments.into_iter().enumerate().map(|(i, (a, b))| {
                    div()
                        .flex_1()
                        .h_full()
                        .when(i == 0, |d| d.rounded_l(cap_r))
                        .when(i == 5, |d| d.rounded_r(cap_r))
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(hex_color(a), 0.0),
                            linear_color_stop(hex_color(b), 1.0),
                        ))
                }));

            let sat_track = div()
                .w_full()
                .h(track_h)
                .rounded(cap_r)
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(hex_color(sat_lo), 0.0),
                    linear_color_stop(hex_color(sat_hi), 1.0),
                ));

            let light_track = h_flex()
                .w_full()
                .h(track_h)
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .rounded_l(cap_r)
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(hex_color(0x000000), 0.0),
                            linear_color_stop(hex_color(vivid_rgb), 1.0),
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .rounded_r(cap_r)
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(hex_color(vivid_rgb), 0.0),
                            linear_color_stop(hex_color(0xFFFFFF), 1.0),
                        )),
                );

            let panel = v_flex()
                .id("cp-unified-panel")
                .w(px(304.))
                .rounded_lg()
                .bg(theme.background)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(move |_, window, cx| {
                    on_close_out(window, cx);
                })
                // Subtle sidebar-tinted header matching Settings modal chrome
                .child(
                    h_flex()
                        .w_full()
                        .h(px(38.))
                        .px_4()
                        .items_center()
                        .justify_between()
                        .bg(theme.sidebar)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(theme.foreground)
                                .child(title),
                        )
                        .child(
                            Button::new("cp-close")
                                .ghost()
                                .xsmall()
                                .cursor_pointer()
                                .icon(Icon::new(IconName::Close).size(px(13.)))
                                .on_click(move |_, window, cx| {
                                    on_close_x(window, cx);
                                }),
                        ),
                )
                // Main body with generous breathing room
                .child(
                    v_flex()
                        .w_full()
                        .p_4()
                        .gap_4()
                        // Clickable live color banner (copies #RRGGBB)
                        .child(
                            h_flex()
                                .id("cp-preview-copy")
                                .w_full()
                                .h(px(42.))
                                .px_3p5()
                                .rounded_md()
                                .bg(hex_color(active_rgb))
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.95))
                                .on_click(move |_, window, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copy_hex.clone(),
                                    ));
                                    window.push_notification("Copied hex color", cx);
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_color(hex_color(preview_fg))
                                        .child(display_hex.clone()),
                                )
                                .child(
                                    Icon::new(IconName::Copy)
                                        .size(px(13.))
                                        .text_color(hex_color(preview_fg).opacity(0.75)),
                                ),
                        )
                        // Unified rounded HSL sliders powered by SettingSlider
                        .child(
                            v_flex()
                                .gap_2p5()
                                .child(
                                    SettingSlider::new(
                                        "cp-hue-reset",
                                        hue_slider,
                                        format!("{h:.0}°"),
                                    )
                                    .label("Hue")
                                    .label_width(px(36.))
                                    .value_width(px(36.))
                                    .full_width()
                                    .track(hue_track)
                                    .thumb_color(hex_color(vivid_rgb))
                                    .accessibility_label("Hue"),
                                )
                                .child(
                                    SettingSlider::new(
                                        "cp-sat-reset",
                                        sat_slider,
                                        format!("{:.0}%", s * 100.0),
                                    )
                                    .label("Sat")
                                    .label_width(px(36.))
                                    .value_width(px(36.))
                                    .full_width()
                                    .track(sat_track)
                                    .thumb_color(hex_color(active_rgb))
                                    .accessibility_label("Saturation"),
                                )
                                .child(
                                    SettingSlider::new(
                                        "cp-light-reset",
                                        light_slider,
                                        format!("{:.0}%", l * 100.0),
                                    )
                                    .label("Light")
                                    .label_width(px(36.))
                                    .value_width(px(36.))
                                    .full_width()
                                    .track(light_track)
                                    .thumb_color(hex_color(active_rgb))
                                    .accessibility_label("Lightness"),
                                ),
                        )
                        .child(div().h(px(1.)).w_full().bg(theme.border))
                        // Borderless uniform circular swatches; only selected shows a crisp ring
                        .child(
                            v_flex()
                                .gap_2p5()
                                .child(
                                    h_flex().w_full().justify_between().items_center().children(
                                        ACCENT_SWATCHES.iter().enumerate().map(|(ix, (_, hex))| {
                                            let val = parse_hex_rgb(hex).unwrap_or(0x2563EB);
                                            let is_sel = val == active_rgb;
                                            let picked = (*hex).to_string();
                                            let cb = on_pick_shared.clone();
                                            div()
                                                .id(("cp-feat", ix))
                                                .size(px(24.))
                                                .rounded_full()
                                                .bg(hex_color(val))
                                                .border_2()
                                                .border_color(if is_sel {
                                                    theme.foreground
                                                } else {
                                                    theme.transparent
                                                })
                                                .cursor_pointer()
                                                .when(!is_sel, |d| {
                                                    d.hover(|st| {
                                                        st.border_color(
                                                            theme.foreground.opacity(0.6),
                                                        )
                                                    })
                                                })
                                                .on_click(move |_, window, cx| {
                                                    cb(picked.clone(), false, window, cx);
                                                })
                                        }),
                                    ),
                                )
                                .children(QUICK_TONES.iter().enumerate().map(|(row_ix, row)| {
                                    let cb_row = on_pick_shared.clone();
                                    h_flex().w_full().justify_between().items_center().children(
                                        row.iter().enumerate().map(|(col_ix, &val)| {
                                            let is_sel = val == active_rgb;
                                            let picked = format_hex_rgb(val);
                                            let cb = cb_row.clone();
                                            div()
                                                .id(("cp-tone", row_ix * 8 + col_ix))
                                                .size(px(24.))
                                                .rounded_full()
                                                .bg(hex_color(val))
                                                .border_2()
                                                .border_color(if is_sel {
                                                    theme.foreground
                                                } else {
                                                    theme.transparent
                                                })
                                                .cursor_pointer()
                                                .when(!is_sel, |d| {
                                                    d.hover(|st| {
                                                        st.border_color(
                                                            theme.foreground.opacity(0.6),
                                                        )
                                                    })
                                                })
                                                .on_click(move |_, window, cx| {
                                                    cb(picked.clone(), false, window, cx);
                                                })
                                        }),
                                    )
                                })),
                        ),
                )
                // Clean theme-native footer with useful RGB readout
                .child(
                    h_flex()
                        .w_full()
                        .h(px(42.))
                        .px_4()
                        .items_center()
                        .justify_between()
                        .bg(theme.sidebar)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(rgb_label),
                        )
                        .child(
                            Button::new("cp-done")
                                .small()
                                .outline()
                                .cursor_pointer()
                                .label("Done")
                                .on_click(move |_, window, cx| {
                                    on_close_done(window, cx);
                                }),
                        ),
                );

            this.child(
                deferred(
                    anchored()
                        .snap_to_window_with_margin(px(12.))
                        .child(div().pt(px(8.)).child(panel)),
                )
                .with_priority(gpui_kit::base::POPUP_PRIORITY),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hsl_round_trip_preserves_colors() {
        for hex in [
            0x000000, 0xFFFFFF, 0x1E1E1E, 0x2563EB, 0xE11D48, 0x10B981, 0xD97706, 0x8B5CF6,
        ] {
            let (h, s, l) = rgb_to_hsl(hex);
            assert_eq!(hsl_to_rgb(h, s, l), hex, "round-trip failed for #{hex:06X}");
        }
    }

    #[test]
    fn quick_tones_has_24_valid_entries() {
        let count: usize = QUICK_TONES.iter().map(|r| r.len()).sum();
        assert_eq!(count, 24);
        for row in QUICK_TONES {
            for &c in row {
                assert!(c <= 0xFF_FFFF);
                assert_eq!(format_hex_rgb(c).len(), 7);
            }
        }
    }

    #[test]
    fn contrasting_text_picks_readable_foreground() {
        assert_eq!(contrasting_text_hex(0xFFFFFF), 0x171717);
        assert_eq!(contrasting_text_hex(0xFBF7EE), 0x171717);
        assert_eq!(contrasting_text_hex(0x1E1E1E), 0xFFFFFF);
        assert_eq!(contrasting_text_hex(0x2563EB), 0xFFFFFF);
    }
}
