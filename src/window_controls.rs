use gpui_kit::component::{ActiveTheme as _, Icon, IconName, WindowExt as _, window_paddings};
use gpui_kit::{
    AnyElement, App, Bounds, ContentMask, CursorStyle, Decorations, Element, ElementId,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Styled as _,
    Window, div, fill, point, px, rgb, size,
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarControlsMode {
    /// Render `EdgeWindowControls` inside the titlebar (Linux client-side decorations).
    CustomEdge,
    /// Use `gpui-component` `TitleBar`'s built-in controls with `WindowControlArea` (Windows).
    BuiltIn,
    /// Neither (e.g., server-side decorations on Linux or macOS native traffic lights).
    None,
}

/// Selects which titlebar window-control renderer to use for the given OS and decoration mode.
pub fn titlebar_controls_mode(is_windows: bool, is_client_decorated: bool) -> TitleBarControlsMode {
    if is_windows {
        TitleBarControlsMode::BuiltIn
    } else if is_client_decorated {
        TitleBarControlsMode::CustomEdge
    } else {
        TitleBarControlsMode::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControlKind {
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone, Copy, Debug, Default)]
struct ControlsStateInner {
    hovered: Option<WindowControlKind>,
    pressed: Option<WindowControlKind>,
}

type ControlsState = Rc<Cell<ControlsStateInner>>;

#[derive(Clone, Copy, Debug)]
struct ControlSlotLayout {
    kind: WindowControlKind,
    visual_bounds: Bounds<Pixels>,
    hit_bounds: Bounds<Pixels>,
}

fn contains_inclusive(bounds: Bounds<Pixels>, pos: Point<Pixels>) -> bool {
    pos.x >= bounds.left()
        && pos.x <= bounds.right()
        && pos.y >= bounds.top()
        && pos.y <= bounds.bottom()
}

pub fn expand_control_hit_bounds(
    slot_bounds: Bounds<Pixels>,
    is_close: bool,
    top_slop: Pixels,
    right_slop: Pixels,
) -> Bounds<Pixels> {
    let extra_right = if is_close { right_slop } else { px(0.) };
    Bounds::new(
        point(slot_bounds.origin.x, slot_bounds.origin.y - top_slop),
        size(
            slot_bounds.size.width + extra_right,
            slot_bounds.size.height + top_slop,
        ),
    )
}

/// Renders full-height, gap-free Minimize / Maximize / Close slots whose rounded pills
/// highlight and trigger reliably even at the very top or top-right screen edges.
pub struct EdgeWindowControls {
    show_minimize: bool,
    show_maximize: bool,
    is_maximized: bool,
    on_close: Rc<dyn Fn(&mut Window, &mut App)>,
}

impl EdgeWindowControls {
    pub fn new(
        show_minimize: bool,
        show_maximize: bool,
        is_maximized: bool,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            show_minimize,
            show_maximize,
            is_maximized,
            on_close: Rc::new(on_close),
        }
    }

    fn slot_kinds(&self) -> Vec<(WindowControlKind, Pixels)> {
        let mut out = Vec::with_capacity(3);
        if self.show_minimize {
            out.push((WindowControlKind::Minimize, px(36.)));
        }
        if self.show_maximize {
            out.push((WindowControlKind::Maximize, px(36.)));
        }
        out.push((WindowControlKind::Close, px(42.)));
        out
    }
}

pub struct EdgeControlsPrepaint {
    slots: Vec<ControlSlotLayout>,
    icons: Vec<AnyElement>,
    hitboxes: Vec<Hitbox>,
    state: ControlsState,
    modal_open: bool,
}

impl Element for EdgeWindowControls {
    type RequestLayoutState = Vec<(WindowControlKind, Pixels)>;
    type PrepaintState = EdgeControlsPrepaint;

    fn id(&self) -> Option<ElementId> {
        Some("edge-window-controls".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let specs = self.slot_kinds();
        let total_w: Pixels = specs.iter().fold(px(0.), |acc, (_, w)| acc + *w);
        let mut style = gpui_kit::Style::default();
        style.size.width = total_w.into();
        style.size.height = px(46.).into();
        style.flex_shrink = 0.0;
        (window.request_layout(style, [], cx), specs)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        specs: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let state = window.with_optional_element_state::<ControlsState, _>(global_id, |prev, _| {
            let state = prev.flatten().unwrap_or_default();
            (state.clone(), Some(state))
        });

        let modal_open = window.has_active_dialog(cx);
        let (top_slop, right_slop, top_limit, right_limit) = match window.window_decorations() {
            Decorations::Client { tiling }
                if window.is_resizable()
                    && !(tiling.top && tiling.bottom && tiling.left && tiling.right) =>
            {
                let paddings = window_paddings(window);
                let win_size = window.window_bounds().get_bounds().size;
                let guard = px(4.5);
                let top_slop = if tiling.top { px(6.) } else { px(0.) };
                let right_slop = if tiling.right { px(8.) } else { px(0.) };
                let top_limit = (!tiling.top).then_some(paddings.top + guard);
                let right_limit =
                    (!tiling.right).then_some((win_size.width - paddings.right - guard).max(px(0.)));
                (top_slop, right_slop, top_limit, right_limit)
            }
            _ => (px(6.), px(8.), None, None),
        };
        let mut slots = Vec::with_capacity(specs.len());
        let mut hitboxes = Vec::with_capacity(specs.len());

        let mut x = bounds.origin.x;
        for (kind, slot_w) in specs.iter().copied() {
            let slot_bounds = Bounds::new(point(x, bounds.origin.y), size(slot_w, bounds.size.height));
            let mut hit_bounds = expand_control_hit_bounds(
                slot_bounds,
                kind == WindowControlKind::Close,
                top_slop,
                right_slop,
            );
            if let Some(min_top) = top_limit {
                if hit_bounds.origin.y < min_top {
                    let delta = min_top - hit_bounds.origin.y;
                    hit_bounds.origin.y = min_top;
                    hit_bounds.size.height = (hit_bounds.size.height - delta).max(px(0.));
                }
            }
            if let Some(max_right) = right_limit {
                if hit_bounds.right() > max_right {
                    hit_bounds.size.width = (max_right - hit_bounds.origin.x).max(px(0.));
                }
            }
            let pill_w = px(30.);
            let pill_h = px(28.);
            let pill_x = if kind == WindowControlKind::Close {
                // Keep visual pill neatly 6px inset from right edge while hit_bounds reaches past edge.
                slot_bounds.right() - pill_w - px(6.)
            } else {
                slot_bounds.origin.x + (slot_w - pill_w) * 0.5
            };
            let pill_y = slot_bounds.origin.y + (slot_bounds.size.height - pill_h) * 0.5;
            let visual_bounds = Bounds::new(point(pill_x, pill_y), size(pill_w, pill_h));

            let hb = window.with_content_mask(Some(ContentMask { bounds: hit_bounds }), |window| {
                window.insert_hitbox(hit_bounds, HitboxBehavior::Normal)
            });
            hitboxes.push(hb);
            slots.push(ControlSlotLayout {
                kind,
                visual_bounds,
                hit_bounds,
            });
            x += slot_w;
        }

        let pos = window.mouse_position();
        let hovered = if modal_open {
            None
        } else {
            slots
                .iter()
                .find(|s| contains_inclusive(s.hit_bounds, pos))
                .map(|s| s.kind)
        };
        let mut st = state.get();
        st.hovered = hovered;
        state.set(st);

        let theme = cx.theme();
        let fg = theme.foreground;
        let close_active = st.hovered == Some(WindowControlKind::Close)
            || st.pressed == Some(WindowControlKind::Close);
        let mut icons = Vec::with_capacity(slots.len());
        for s in &slots {
            let icon_name = match s.kind {
                WindowControlKind::Minimize => IconName::WindowMinimize,
                WindowControlKind::Maximize => {
                    if self.is_maximized {
                        IconName::WindowRestore
                    } else {
                        IconName::WindowMaximize
                    }
                }
                WindowControlKind::Close => IconName::WindowClose,
            };
            let color = if s.kind == WindowControlKind::Close && close_active {
                rgb(0xffffff).into()
            } else {
                fg
            };
            let mut icon_el = div()
                .w(s.visual_bounds.size.width)
                .h(s.visual_bounds.size.height)
                .flex()
                .items_center()
                .justify_center()
                .text_color(color)
                .child(Icon::new(icon_name).size(px(14.)))
                .into_any_element();
            icon_el.prepaint_as_root(
                s.visual_bounds.origin,
                s.visual_bounds.size.into(),
                window,
                cx,
            );
            icons.push(icon_el);
        }

        EdgeControlsPrepaint {
            slots,
            icons,
            hitboxes,
            state,
            modal_open,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view_id = window.current_view();
        let secondary_hover = cx.theme().secondary_hover;
        let secondary_active = cx.theme().secondary_active;
        let st = prepaint.state.get();

        for hb in &prepaint.hitboxes {
            window.set_cursor_style(CursorStyle::PointingHand, hb);
        }

        for (slot, icon_el) in prepaint.slots.iter().zip(prepaint.icons.iter_mut()) {
            let is_hovered = st.hovered == Some(slot.kind);
            let is_pressed = st.pressed == Some(slot.kind);
            let pill_bg = match (slot.kind, is_hovered, is_pressed) {
                (WindowControlKind::Close, _, true) => Some(gpui_kit::Hsla::from(rgb(0xb91c1c))),
                (WindowControlKind::Close, true, false) => {
                    Some(gpui_kit::Hsla::from(rgb(0xd93829)))
                }
                (_, _, true) => Some(secondary_active),
                (_, true, false) => Some(secondary_hover),
                _ => None,
            };
            if let Some(bg) = pill_bg {
                window.paint_quad(fill(slot.visual_bounds, bg).corner_radii(px(7.)));
            }
            icon_el.paint(window, cx);
        }

        let modal_open = prepaint.modal_open;
        let slots = prepaint.slots.clone();
        let state = prepaint.state.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
            if !phase.capture() {
                return;
            }
            let next_hover = if modal_open {
                None
            } else {
                slots
                    .iter()
                    .find(|s| contains_inclusive(s.hit_bounds, event.position))
                    .map(|s| s.kind)
            };
            let mut cur = state.get();
            if cur.hovered != next_hover {
                cur.hovered = next_hover;
                state.set(cur);
                cx.notify(view_id);
            }
        });

        let slots = prepaint.slots.clone();
        let state = prepaint.state.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if modal_open || !phase.capture() || event.button != MouseButton::Left {
                return;
            }
            let Some(hit) = slots
                .iter()
                .find(|s| contains_inclusive(s.hit_bounds, event.position))
            else {
                return;
            };
            let mut cur = state.get();
            cur.pressed = Some(hit.kind);
            cur.hovered = Some(hit.kind);
            state.set(cur);
            window.prevent_default();
            cx.stop_propagation();
            cx.notify(view_id);
        });

        let slots = prepaint.slots.clone();
        let state = prepaint.state.clone();
        let on_close = self.on_close.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if !phase.capture() || event.button != MouseButton::Left {
                return;
            }
            let mut cur = state.get();
            let Some(pressed) = cur.pressed.take() else {
                return;
            };
            state.set(cur);
            if modal_open {
                cx.notify(view_id);
                return;
            }
            let released_inside = slots
                .iter()
                .find(|s| s.kind == pressed && contains_inclusive(s.hit_bounds, event.position));
            if released_inside.is_some() {
                cx.stop_propagation();
                match pressed {
                    WindowControlKind::Minimize => window.minimize_window(),
                    WindowControlKind::Maximize => window.zoom_window(),
                    WindowControlKind::Close => on_close(window, cx),
                }
            }
            cx.notify(view_id);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_hit_bounds_reach_top_and_right_screen_edges() {
        let slot = Bounds::new(point(px(958.), px(0.)), size(px(42.), px(46.)));
        let hit = expand_control_hit_bounds(slot, true, px(6.), px(8.));
        assert!(contains_inclusive(hit, point(px(1000.), px(0.))));
        assert!(contains_inclusive(hit, point(px(1004.), px(-2.))));
        assert!(contains_inclusive(hit, point(px(958.), px(45.))));
        assert!(!contains_inclusive(hit, point(px(957.), px(20.))));
    }

    #[test]
    fn titlebar_controls_mode_picks_builtin_on_windows_and_custom_on_linux_csd() {
        assert_eq!(
            titlebar_controls_mode(true, false),
            TitleBarControlsMode::BuiltIn
        );
        assert_eq!(
            titlebar_controls_mode(true, true),
            TitleBarControlsMode::BuiltIn
        );
        assert_eq!(
            titlebar_controls_mode(false, true),
            TitleBarControlsMode::CustomEdge
        );
        assert_eq!(
            titlebar_controls_mode(false, false),
            TitleBarControlsMode::None
        );
    }

    #[test]
    fn adjacent_slots_leave_no_dead_gaps_between_controls() {
        let min_slot = Bounds::new(point(px(886.), px(0.)), size(px(36.), px(46.)));
        let max_slot = Bounds::new(point(px(922.), px(0.)), size(px(36.), px(46.)));
        let close_slot = Bounds::new(point(px(958.), px(0.)), size(px(42.), px(46.)));

        let min_hit = expand_control_hit_bounds(min_slot, false, px(6.), px(8.));
        let max_hit = expand_control_hit_bounds(max_slot, false, px(6.), px(8.));
        let close_hit = expand_control_hit_bounds(close_slot, true, px(6.), px(8.));

        // Every x across all 3 buttons hits one of the slots even at y = 0 or y = 45.
        for x in 886..=1004 {
            for y in [0.0f32, 2.0, 23.0, 45.0] {
                let p = point(px(x as f32), px(y));
                assert!(
                    contains_inclusive(min_hit, p)
                        || contains_inclusive(max_hit, p)
                        || contains_inclusive(close_hit, p),
                    "dead spot at ({x}, {y})"
                );
            }
        }
    }
}
