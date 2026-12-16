use gpui_kit::base::ScrollbarHandle;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::{
    App, Axis, Bounds, ContentMask, CursorStyle, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PaintQuad, Pixels, Point, Position, Size, Style, Window, fill, point, px,
    relative, size,
};
use std::cell::Cell;
use std::rc::Rc;

const TRACK_HIT_WIDTH: Pixels = px(18.);
const THUMB_IDLE_WIDTH: Pixels = px(6.);
const THUMB_ACTIVE_WIDTH: Pixels = px(8.);
const THUMB_IDLE_INSET: Pixels = px(3.);
const THUMB_ACTIVE_INSET: Pixels = px(2.);
const MIN_THUMB_LEN: Pixels = px(36.);

#[derive(Clone, Copy, Debug, Default)]
struct EdgeDragInner {
    hovered_axis: Option<Axis>,
    drag_axis: Option<Axis>,
    drag_grab: Pixels,
    // Track thumb geometry of the most recent frame for move/drag continuity.
    v_track_start: Pixels,
    v_travel: Pixels,
    v_max_scroll: Pixels,
    h_track_start: Pixels,
    h_travel: Pixels,
    h_max_scroll: Pixels,
}

type EdgeDragState = Rc<Cell<EdgeDragInner>>;

#[derive(Clone, Copy, Debug)]
struct AxisLayout {
    axis: Axis,
    hit_bounds: Bounds<Pixels>,
    track_start: Pixels,
    thumb_start: Pixels,
    thumb_len: Pixels,
    max_scroll: Pixels,
    travel: Pixels,
}

fn contains_inclusive(bounds: Bounds<Pixels>, pos: Point<Pixels>) -> bool {
    pos.x >= bounds.left()
        && pos.x <= bounds.right()
        && pos.y >= bounds.top()
        && pos.y <= bounds.bottom()
}

pub(crate) fn compute_scroll_from_pointer(
    pointer_coord: Pixels,
    drag_grab: Pixels,
    track_start: Pixels,
    travel: Pixels,
    max_scroll: Pixels,
) -> Pixels {
    if travel <= px(0.5) || max_scroll <= px(0.) {
        return px(0.);
    }
    let ratio = ((pointer_coord - drag_grab - track_start) / travel).clamp(0.0, 1.0);
    -(max_scroll * ratio)
}

/// Edge-friendly scrollbar supporting:
/// - Full screen-edge pointer hits (`+right_slop` past viewport right edge), immune to border resize steals
/// - Immediate drag-to-scroll from anywhere along the track (not only directly on top of the thumb)
pub struct EdgeScrollbar<H: ScrollbarHandle + Clone + 'static> {
    id: ElementId,
    handle: H,
    viewport_override: Option<Bounds<Pixels>>,
    content_override: Option<Size<Pixels>>,
    both_axes: bool,
    bottom_inset: Pixels,
    right_slop: Pixels,
}

impl<H: ScrollbarHandle + Clone + 'static> EdgeScrollbar<H> {
    pub fn vertical(id: impl Into<ElementId>, handle: H) -> Self {
        Self {
            id: id.into(),
            handle,
            viewport_override: None,
            content_override: None,
            both_axes: false,
            bottom_inset: px(4.),
            right_slop: px(0.),
        }
    }

    pub fn both_axes(mut self, both: bool) -> Self {
        self.both_axes = both;
        self
    }

    pub fn viewport_bounds(mut self, bounds: Bounds<Pixels>) -> Self {
        self.viewport_override = Some(bounds);
        self
    }

    pub fn content_size(mut self, size: Size<Pixels>) -> Self {
        self.content_override = Some(size);
        self
    }

    pub fn bottom_inset(mut self, inset: Pixels) -> Self {
        self.bottom_inset = inset;
        self
    }

    /// Extra pointer slop extending past the viewport's right edge so slammed screen-edge clicks hit.
    pub fn right_edge_slop(mut self, slop: Pixels) -> Self {
        self.right_slop = slop;
        self
    }
}

pub struct EdgePrepaint {
    viewport: Bounds<Pixels>,
    axes: Vec<AxisLayout>,
    hitboxes: Vec<Hitbox>,
    state: EdgeDragState,
    modal_open: bool,
}

impl<H: ScrollbarHandle + Clone + 'static> Element for EdgeScrollbar<H> {
    type RequestLayoutState = ();
    type PrepaintState = EdgePrepaint;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
        let mut style = Style::default();
        style.position = Position::Absolute;
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let state = window.with_optional_element_state::<EdgeDragState, _>(global_id, |prev, _| {
            let state = prev.flatten().unwrap_or_default();
            (state.clone(), Some(state))
        });

        let viewport = self
            .viewport_override
            .unwrap_or_else(|| self.handle.viewport_bounds());
        let viewport = if viewport.size.width <= px(0.) || viewport.size.height <= px(0.) {
            bounds
        } else {
            viewport
        };
        let content = self
            .content_override
            .unwrap_or_else(|| self.handle.content_size());
        let modal_open = window.has_active_dialog(cx);

        let mut axes = Vec::new();
        let mut hitboxes = Vec::new();

        let max_y = (content.height - viewport.size.height).max(px(0.));
        if max_y > px(0.5) {
            let track_start = viewport.top() + px(4.);
            let track_end = (viewport.bottom() - self.bottom_inset).max(track_start + px(24.));
            let track_len = (track_end - track_start).max(px(1.));
            let ratio_visible = (viewport.size.height / content.height).clamp(0.0, 1.0);
            let thumb_len = (track_len * ratio_visible).clamp(MIN_THUMB_LEN.min(track_len), track_len);
            let travel = (track_len - thumb_len).max(px(0.));
            let current_scroll = (-self.handle.offset().y).clamp(px(0.), max_y);
            let thumb_start = if travel > px(0.) {
                track_start + travel * (current_scroll / max_y)
            } else {
                track_start
            };
            let hit_bounds = Bounds::new(
                point(viewport.right() - TRACK_HIT_WIDTH, track_start - px(4.)),
                size(TRACK_HIT_WIDTH + self.right_slop, track_len + px(4.)),
            );
            let hb = window.with_content_mask(Some(ContentMask { bounds: hit_bounds }), |window| {
                window.insert_hitbox(hit_bounds, HitboxBehavior::Normal)
            });
            hitboxes.push(hb);
            axes.push(AxisLayout {
                axis: Axis::Vertical,
                hit_bounds,
                track_start,
                thumb_start,
                thumb_len,
                max_scroll: max_y,
                travel,
            });
        }

        let max_x = if self.both_axes {
            (content.width - viewport.size.width).max(px(0.))
        } else {
            px(0.)
        };
        if max_x > px(0.5) {
            let track_start = viewport.left() + px(4.);
            let right_reserve = if max_y > px(0.5) { px(20.) } else { px(6.) };
            let track_end = (viewport.right() - right_reserve).max(track_start + px(24.));
            let track_len = (track_end - track_start).max(px(1.));
            let ratio_visible = (viewport.size.width / content.width).clamp(0.0, 1.0);
            let thumb_len = (track_len * ratio_visible).clamp(MIN_THUMB_LEN.min(track_len), track_len);
            let travel = (track_len - thumb_len).max(px(0.));
            let current_scroll = (-self.handle.offset().x).clamp(px(0.), max_x);
            let thumb_start = if travel > px(0.) {
                track_start + travel * (current_scroll / max_x)
            } else {
                track_start
            };
            let hit_bounds = Bounds::new(
                point(track_start, viewport.bottom() - TRACK_HIT_WIDTH),
                size(track_len, TRACK_HIT_WIDTH + px(4.)),
            );
            let hb = window.with_content_mask(Some(ContentMask { bounds: hit_bounds }), |window| {
                window.insert_hitbox(hit_bounds, HitboxBehavior::Normal)
            });
            hitboxes.push(hb);
            axes.push(AxisLayout {
                axis: Axis::Horizontal,
                hit_bounds,
                track_start,
                thumb_start,
                thumb_len,
                max_scroll: max_x,
                travel,
            });
        }

        let mut inner = state.get();
        let mouse_pos = window.mouse_position();
        inner.hovered_axis = if modal_open {
            None
        } else {
            axes.iter()
                .find(|a| contains_inclusive(a.hit_bounds, mouse_pos))
                .map(|a| a.axis)
        };
        for a in &axes {
            match a.axis {
                Axis::Vertical => {
                    inner.v_track_start = a.track_start;
                    inner.v_travel = a.travel;
                    inner.v_max_scroll = a.max_scroll;
                }
                Axis::Horizontal => {
                    inner.h_track_start = a.track_start;
                    inner.h_travel = a.travel;
                    inner.h_max_scroll = a.max_scroll;
                }
            }
        }
        state.set(inner);

        EdgePrepaint {
            viewport,
            axes,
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
        if prepaint.axes.is_empty() {
            return;
        }
        let view_id = window.current_view();
        let theme = cx.theme();
        let inner = prepaint.state.get();

        for hb in &prepaint.hitboxes {
            window.set_cursor_style(CursorStyle::Arrow, hb);
        }

        let mut quads: Vec<PaintQuad> = Vec::with_capacity(prepaint.axes.len());
        for a in &prepaint.axes {
            let active = inner.drag_axis == Some(a.axis);
            let hovered = inner.hovered_axis == Some(a.axis);
            let (width, inset) = if active || hovered {
                (THUMB_ACTIVE_WIDTH, THUMB_ACTIVE_INSET)
            } else {
                (THUMB_IDLE_WIDTH, THUMB_IDLE_INSET)
            };
            let bg = if active {
                theme.muted_foreground.opacity(0.85)
            } else if hovered {
                theme.scrollbar_thumb_hover
            } else {
                theme.scrollbar_thumb
            };
            let thumb_bounds = match a.axis {
                Axis::Vertical => Bounds::new(
                    point(prepaint.viewport.right() - inset - width, a.thumb_start),
                    size(width, a.thumb_len),
                ),
                Axis::Horizontal => Bounds::new(
                    point(a.thumb_start, prepaint.viewport.bottom() - inset - width),
                    size(a.thumb_len, width),
                ),
            };
            let radius = (width / 2.).max(px(2.));
            quads.push(fill(thumb_bounds, bg).corner_radii(radius));
        }

        for q in quads {
            window.paint_quad(q);
        }

        let modal_open = prepaint.modal_open;
        let state = prepaint.state.clone();
        let axes = prepaint.axes.clone();
        let handle = self.handle.clone();

        // Use capture phase for MouseDown so right-edge drags beat WindowBorder resize zones and text cursor moves.
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if modal_open || !phase.capture() || event.button != MouseButton::Left {
                return;
            }
            let Some(hit) = axes.iter().find(|a| contains_inclusive(a.hit_bounds, event.position))
            else {
                return;
            };

            let coord = match hit.axis {
                Axis::Vertical => event.position.y,
                Axis::Horizontal => event.position.x,
            };
            let on_thumb = coord >= hit.thumb_start && coord <= hit.thumb_start + hit.thumb_len;
            let grab = if on_thumb {
                coord - hit.thumb_start
            } else {
                let centered_grab = hit.thumb_len * 0.5;
                let new_coord = compute_scroll_from_pointer(
                    coord,
                    centered_grab,
                    hit.track_start,
                    hit.travel,
                    hit.max_scroll,
                );
                let cur = handle.offset();
                match hit.axis {
                    Axis::Vertical => handle.set_offset(point(cur.x, new_coord)),
                    Axis::Horizontal => handle.set_offset(point(new_coord, cur.y)),
                }
                centered_grab
            };

            handle.start_drag();
            let mut st = state.get();
            st.drag_axis = Some(hit.axis);
            st.drag_grab = grab;
            st.hovered_axis = Some(hit.axis);
            state.set(st);

            window.prevent_default();
            cx.stop_propagation();
            cx.notify(view_id);
        });

        let state = prepaint.state.clone();
        let axes = prepaint.axes.clone();
        let handle = self.handle.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
            if !phase.capture() {
                return;
            }
            let mut st = state.get();
            if let Some(axis) = st.drag_axis {
                if !event.dragging() {
                    handle.end_drag();
                    st.drag_axis = None;
                    state.set(st);
                    cx.notify(view_id);
                    return;
                }
                cx.stop_propagation();
                let cur = handle.offset();
                match axis {
                    Axis::Vertical => {
                        let new_y = compute_scroll_from_pointer(
                            event.position.y,
                            st.drag_grab,
                            st.v_track_start,
                            st.v_travel,
                            st.v_max_scroll,
                        );
                        if cur.y != new_y {
                            handle.set_offset(point(cur.x, new_y));
                        }
                    }
                    Axis::Horizontal => {
                        let new_x = compute_scroll_from_pointer(
                            event.position.x,
                            st.drag_grab,
                            st.h_track_start,
                            st.h_travel,
                            st.h_max_scroll,
                        );
                        if cur.x != new_x {
                            handle.set_offset(point(new_x, cur.y));
                        }
                    }
                }
                cx.notify(view_id);
                return;
            }

            let next_hover = if modal_open {
                None
            } else {
                axes.iter()
                    .find(|a| contains_inclusive(a.hit_bounds, event.position))
                    .map(|a| a.axis)
            };
            if next_hover != st.hovered_axis {
                st.hovered_axis = next_hover;
                state.set(st);
                cx.notify(view_id);
            }
        });

        let state = prepaint.state.clone();
        let handle = self.handle.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if !phase.capture() || event.button != MouseButton::Left {
                return;
            }
            let mut st = state.get();
            if st.drag_axis.take().is_some() {
                handle.end_drag();
                state.set(st);
                cx.stop_propagation();
                cx.notify(view_id);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_hit_includes_exact_right_edge_and_slop() {
        let hit = Bounds::new(point(px(982.), px(4.)), size(px(26.), px(500.)));
        assert!(contains_inclusive(hit, point(px(999.), px(200.))));
        assert!(contains_inclusive(hit, point(px(1000.), px(200.))));
        assert!(contains_inclusive(hit, point(px(1004.), px(200.))));
        assert!(!contains_inclusive(hit, point(px(980.), px(200.))));
    }

    #[test]
    fn compute_scroll_clamps_to_valid_range() {
        assert_eq!(
            compute_scroll_from_pointer(px(10.), px(20.), px(20.), px(200.), px(1000.)),
            px(0.)
        );
        assert_eq!(
            compute_scroll_from_pointer(px(140.), px(20.), px(20.), px(200.), px(1000.)),
            px(-500.)
        );
        assert_eq!(
            compute_scroll_from_pointer(px(300.), px(20.), px(20.), px(200.), px(1000.)),
            px(-1000.)
        );
    }
}
