use gpui_kit::base::ScrollbarHandle;
use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, window_paddings};
use gpui_kit::{
    App, Axis, Bounds, ContentMask, CursorStyle, Decorations, Element, ElementId,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, Position, Size, Style,
    Window, fill, point, px, relative, size,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const TRACK_HIT_WIDTH: Pixels = px(18.);
const THUMB_IDLE_WIDTH: Pixels = px(6.);
const THUMB_ACTIVE_WIDTH: Pixels = px(8.);
const THUMB_IDLE_INSET_MAXIMIZED: Pixels = px(3.);
const THUMB_ACTIVE_INSET_MAXIMIZED: Pixels = px(2.);
const THUMB_WINDOWED_INSET: Pixels = px(4.);
const MIN_THUMB_LEN: Pixels = px(36.);
/// Matches `WindowBorder`'s `RESIZE_HIT_SIZE` (4px) plus a 0.5px guard so
/// scrollbar hitboxes and thumbnails never overlap the resize border zone.
const RESIZE_BORDER_GUARD: Pixels = px(4.5);

/// Height of the subtle transparent-to-background bottom overflow fade in the editor canvas.
pub const EDITOR_BOTTOM_FADE_HEIGHT: f32 = 32.0;

/// Computes the opacity (`0.0..=1.0`) for the editor bottom scroll-overflow fade.
/// Returns `0.0` when content fits within the viewport or is scrolled to the bottom.
pub fn editor_bottom_fade_alpha(content_height: f64, viewport_height: f64, scroll_y: f64) -> f32 {
    let max_scroll = content_height - viewport_height;
    if !max_scroll.is_finite() || !scroll_y.is_finite() || max_scroll <= 1.0 {
        return 0.0;
    }
    let remaining_below = (max_scroll + scroll_y).max(0.0);
    (remaining_below / f64::from(EDITOR_BOTTOM_FADE_HEIGHT)).clamp(0.0, 1.0) as f32
}

#[derive(Clone, Copy, Debug)]
struct EdgeDragInner {
    hovered_axis: Option<Axis>,
    drag_axis: Option<Axis>,
    drag_grab: Pixels,
    last_offset: Option<Point<Pixels>>,
    last_scroll_at: Option<Instant>,
    idle_timer_scheduled: bool,
    vis_from: f32,
    vis_target: f32,
    vis_started_at: Instant,
    vis_duration: Duration,
    // Track thumb geometry of the most recent frame for move/drag continuity.
    v_track_start: Pixels,
    v_travel: Pixels,
    v_max_scroll: Pixels,
    h_track_start: Pixels,
    h_travel: Pixels,
    h_max_scroll: Pixels,
}

impl Default for EdgeDragInner {
    fn default() -> Self {
        Self {
            hovered_axis: None,
            drag_axis: None,
            drag_grab: px(0.),
            last_offset: None,
            last_scroll_at: None,
            idle_timer_scheduled: false,
            vis_from: 0.0,
            vis_target: 0.0,
            vis_started_at: Instant::now(),
            vis_duration: Duration::ZERO,
            v_track_start: px(0.),
            v_travel: px(0.),
            v_max_scroll: px(0.),
            h_track_start: px(0.),
            h_travel: px(0.),
            h_max_scroll: px(0.),
        }
    }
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
    thumb_idle_inset: Pixels,
    thumb_active_inset: Pixels,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ResizeExclusion {
    pub(crate) right_limit: Option<Pixels>,
    pub(crate) bottom_limit: Option<Pixels>,
    pub(crate) allow_right_slop: bool,
    pub(crate) allow_bottom_slop: bool,
}

fn compute_resize_exclusion(
    decorations: Decorations,
    is_resizable: bool,
    window_size: Size<Pixels>,
    paddings: gpui_kit::Edges<Pixels>,
) -> ResizeExclusion {
    let Decorations::Client { tiling } = decorations else {
        return ResizeExclusion {
            right_limit: None,
            bottom_limit: None,
            allow_right_slop: true,
            allow_bottom_slop: true,
        };
    };
    let all_tiled = tiling.top && tiling.bottom && tiling.left && tiling.right;
    if !is_resizable || all_tiled {
        return ResizeExclusion {
            right_limit: None,
            bottom_limit: None,
            allow_right_slop: tiling.right || all_tiled,
            allow_bottom_slop: tiling.bottom || all_tiled,
        };
    }
    let right_limit = if !tiling.right {
        Some((window_size.width - paddings.right - RESIZE_BORDER_GUARD).max(px(0.)))
    } else {
        None
    };
    let bottom_limit = if !tiling.bottom {
        Some((window_size.height - paddings.bottom - RESIZE_BORDER_GUARD).max(px(0.)))
    } else {
        None
    };
    ResizeExclusion {
        right_limit,
        bottom_limit,
        allow_right_slop: tiling.right,
        allow_bottom_slop: tiling.bottom,
    }
}

fn window_resize_exclusion(window: &Window) -> ResizeExclusion {
    compute_resize_exclusion(
        window.window_decorations(),
        window.is_resizable(),
        window.window_bounds().get_bounds().size,
        window_paddings(window),
    )
}

pub(crate) fn compute_vertical_hit_bounds(
    viewport: Bounds<Pixels>,
    track_start: Pixels,
    track_end: Pixels,
    right_slop: Pixels,
    exclusion: ResizeExclusion,
) -> Bounds<Pixels> {
    let hit_right = if exclusion.allow_right_slop {
        viewport.right() + right_slop
    } else if let Some(limit) = exclusion.right_limit {
        viewport.right().min(limit)
    } else {
        viewport.right()
    };
    let hit_left = (viewport.right() - TRACK_HIT_WIDTH).min(hit_right);
    let hit_top = track_start - px(4.);
    let hit_bottom = {
        let base = track_end + px(4.);
        if let Some(limit) = exclusion.bottom_limit {
            base.min(limit)
        } else {
            base
        }
    };
    Bounds::new(
        point(hit_left, hit_top),
        size(
            (hit_right - hit_left).max(px(0.)),
            (hit_bottom - hit_top).max(px(0.)),
        ),
    )
}

pub(crate) fn compute_horizontal_hit_bounds(
    viewport: Bounds<Pixels>,
    track_start: Pixels,
    track_end: Pixels,
    exclusion: ResizeExclusion,
) -> Bounds<Pixels> {
    let hit_bottom = if exclusion.allow_bottom_slop {
        viewport.bottom() + px(4.)
    } else if let Some(limit) = exclusion.bottom_limit {
        viewport.bottom().min(limit)
    } else {
        viewport.bottom()
    };
    let hit_top = (viewport.bottom() - TRACK_HIT_WIDTH).min(hit_bottom);
    let hit_right = if let Some(limit) = exclusion.right_limit {
        track_end.min(limit)
    } else {
        track_end
    };
    Bounds::new(
        point(track_start, hit_top),
        size(
            (hit_right - track_start).max(px(0.)),
            (hit_bottom - hit_top).max(px(0.)),
        ),
    )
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

fn sample_visibility(inner: &EdgeDragInner, now: Instant) -> (f32, bool) {
    if (inner.vis_from - inner.vis_target).abs() <= f32::EPSILON || inner.vis_duration.is_zero() {
        return (inner.vis_target, false);
    }
    let t = now
        .saturating_duration_since(inner.vis_started_at)
        .as_secs_f32()
        / inner.vis_duration.as_secs_f32();
    if t >= 1.0 {
        (inner.vis_target, false)
    } else {
        let clamped = t.clamp(0.0, 1.0);
        let eased = if inner.vis_target > inner.vis_from {
            let inv = 1.0 - clamped;
            1.0 - inv * inv * inv
        } else {
            clamped * clamped
        };
        (
            inner.vis_from + (inner.vis_target - inner.vis_from) * eased,
            true,
        )
    }
}

pub(crate) fn wants_scrollbar_visible(
    mode: ScrollbarMode,
    is_hovered: bool,
    is_dragging: bool,
    currently_visible: bool,
    last_scroll_at: Option<Instant>,
    idle: Duration,
    now: Instant,
) -> bool {
    if matches!(mode, ScrollbarMode::Always) || is_dragging {
        return true;
    }
    let hover_keeps_visible = is_hovered
        && (matches!(mode, ScrollbarMode::Hover)
            || (matches!(mode, ScrollbarMode::Scrolling) && currently_visible));
    let scroll_recent = last_scroll_at.is_some_and(|t| now.saturating_duration_since(t) < idle);
    hover_keeps_visible || scroll_recent
}

/// Edge-friendly scrollbar supporting:
/// - Auto-hide fading aligned with the theme's `ScrollbarMode` and motion timings
/// - Full screen-edge pointer hits (`+right_slop`) when maximized or tiled against that edge
/// - Clean exclusion of `WindowBorder` resize bands when unmaximized/resizable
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

    /// Extra pointer slop extending past the viewport's right edge when that edge is not resizable.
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
    mode: ScrollbarMode,
    opacity: f32,
    visible: bool,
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
        let exclusion = window_resize_exclusion(window);

        let mut axes = Vec::new();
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
            let hit_bounds = compute_vertical_hit_bounds(
                viewport,
                track_start,
                track_end,
                self.right_slop,
                exclusion,
            );
            let (thumb_idle_inset, thumb_active_inset) = if exclusion.right_limit.is_some() {
                (THUMB_WINDOWED_INSET, THUMB_WINDOWED_INSET)
            } else {
                (THUMB_IDLE_INSET_MAXIMIZED, THUMB_ACTIVE_INSET_MAXIMIZED)
            };
            axes.push(AxisLayout {
                axis: Axis::Vertical,
                hit_bounds,
                track_start,
                thumb_start,
                thumb_len,
                max_scroll: max_y,
                travel,
                thumb_idle_inset,
                thumb_active_inset,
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
            let hit_bounds =
                compute_horizontal_hit_bounds(viewport, track_start, track_end, exclusion);
            let (thumb_idle_inset, thumb_active_inset) = if exclusion.bottom_limit.is_some() {
                (THUMB_WINDOWED_INSET, THUMB_WINDOWED_INSET)
            } else {
                (THUMB_IDLE_INSET_MAXIMIZED, THUMB_ACTIVE_INSET_MAXIMIZED)
            };
            axes.push(AxisLayout {
                axis: Axis::Horizontal,
                hit_bounds,
                track_start,
                thumb_start,
                thumb_len,
                max_scroll: max_x,
                travel,
                thumb_idle_inset,
                thumb_active_inset,
            });
        }

        let now = Instant::now();
        let mode = cx.theme().scrollbar_mode;
        let (idle_dur, enter_dur, exit_dur) = if cx.has_global::<gpui_kit::base::Theme>() {
            let m = cx.global::<gpui_kit::base::Theme>().scrollbar.motion();
            (m.idle(), m.enter(), m.exit())
        } else {
            (
                Duration::from_millis(650),
                Duration::from_millis(120),
                Duration::from_millis(220),
            )
        };
        let reduce_motion = cx.reduce_motion();
        let (enter_dur, exit_dur) = if matches!(mode, ScrollbarMode::Always) || reduce_motion {
            (Duration::ZERO, Duration::ZERO)
        } else {
            (enter_dur, exit_dur)
        };

        let mut inner = state.get();
        let current_offset = self.handle.offset();
        if let Some(prev) = inner.last_offset {
            if prev != current_offset {
                inner.last_offset = Some(current_offset);
                if !axes.is_empty() {
                    inner.last_scroll_at = Some(now);
                }
            }
        } else {
            // Baseline offset on initial layout/file open does not trigger a scroll reveal.
            inner.last_offset = Some(current_offset);
        }

        if axes.is_empty() {
            inner.hovered_axis = None;
            inner.drag_axis = None;
            inner.last_scroll_at = None;
            inner.vis_from = 0.0;
            inner.vis_target = 0.0;
            inner.vis_duration = Duration::ZERO;
            state.set(inner);
            return EdgePrepaint {
                viewport,
                axes,
                hitboxes: Vec::new(),
                state,
                modal_open,
                mode,
                opacity: 0.0,
                visible: false,
            };
        }

        let mouse_pos = window.mouse_position();
        let hovered_hit = if modal_open {
            None
        } else {
            axes.iter()
                .find(|a| contains_inclusive(a.hit_bounds, mouse_pos))
                .map(|a| a.axis)
        };
        let currently_visible = sample_visibility(&inner, now).0 > 0.0;
        let is_dragging = inner.drag_axis.is_some();
        let wants_visible = wants_scrollbar_visible(
            mode,
            hovered_hit.is_some(),
            is_dragging,
            currently_visible,
            inner.last_scroll_at,
            idle_dur,
            now,
        );

        let hover_active = hovered_hit.is_some()
            && (wants_visible || matches!(mode, ScrollbarMode::Hover | ScrollbarMode::Always));
        inner.hovered_axis = if hover_active { hovered_hit } else { None };
        if hover_active && !matches!(mode, ScrollbarMode::Always) {
            inner.last_scroll_at = Some(now);
        }

        let target = if wants_visible { 1.0 } else { 0.0 };
        if (inner.vis_target - target).abs() > f32::EPSILON {
            let (cur_op, _) = sample_visibility(&inner, now);
            let dist = (target - cur_op).abs();
            let dur = if wants_visible { enter_dur } else { exit_dur };
            inner.vis_from = cur_op;
            inner.vis_target = target;
            inner.vis_started_at = now;
            inner.vis_duration = dur.mul_f32(dist);
        }

        let (opacity, anim_running) = sample_visibility(&inner, now);
        if anim_running {
            window.request_animation_frame();
        }

        if !is_dragging && !hover_active && !matches!(mode, ScrollbarMode::Always) {
            if let Some(last_t) = inner.last_scroll_at {
                let elapsed = now.saturating_duration_since(last_t);
                if elapsed < idle_dur && !inner.idle_timer_scheduled {
                    inner.idle_timer_scheduled = true;
                    let state_timer = state.clone();
                    let current_view = window.current_view();
                    let next_delay = idle_dur - elapsed;
                    window
                        .spawn(cx, async move |cx| {
                            cx.background_executor().timer(next_delay).await;
                            let mut st = state_timer.get();
                            st.idle_timer_scheduled = false;
                            state_timer.set(st);
                            cx.update(|_, cx| cx.notify(current_view)).ok();
                        })
                        .detach();
                }
            }
        }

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

        let visible = wants_visible || opacity > 0.001;
        let mut hitboxes = Vec::new();
        if visible {
            for a in &axes {
                if a.hit_bounds.size.width > px(0.) && a.hit_bounds.size.height > px(0.) {
                    let hb = window.with_content_mask(
                        Some(ContentMask {
                            bounds: a.hit_bounds,
                        }),
                        |window| window.insert_hitbox(a.hit_bounds, HitboxBehavior::Normal),
                    );
                    hitboxes.push(hb);
                }
            }
        }

        EdgePrepaint {
            viewport,
            axes,
            hitboxes,
            state,
            modal_open,
            mode,
            opacity,
            visible,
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

        if prepaint.visible {
            for hb in &prepaint.hitboxes {
                window.set_cursor_style(CursorStyle::Arrow, hb);
            }
        }

        if prepaint.opacity > 0.001 {
            let mut quads: Vec<PaintQuad> = Vec::with_capacity(prepaint.axes.len());
            for a in &prepaint.axes {
                let active = inner.drag_axis == Some(a.axis);
                let hovered = inner.hovered_axis == Some(a.axis);
                let (width, inset) = if active || hovered {
                    (THUMB_ACTIVE_WIDTH, a.thumb_active_inset)
                } else {
                    (THUMB_IDLE_WIDTH, a.thumb_idle_inset)
                };
                let base_bg = if active {
                    theme.muted_foreground.opacity(0.85)
                } else if hovered {
                    theme.scrollbar_thumb_hover
                } else {
                    theme.scrollbar_thumb
                };
                let bg = base_bg.opacity(prepaint.opacity);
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
        }

        let modal_open = prepaint.modal_open;
        let visible = prepaint.visible;
        let mode = prepaint.mode;
        let state = prepaint.state.clone();
        let axes = prepaint.axes.clone();
        let handle = self.handle.clone();

        // Use capture phase for MouseDown so visible track drags beat text cursor moves,
        // while still staying strictly outside WindowBorder resize bands when unmaximized.
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if !visible || modal_open || !phase.capture() || event.button != MouseButton::Left {
                return;
            }
            let Some(hit) = axes
                .iter()
                .find(|a| contains_inclusive(a.hit_bounds, event.position))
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
            st.last_scroll_at = Some(Instant::now());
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
                    st.last_scroll_at = Some(Instant::now());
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

            let allow_hover =
                visible || matches!(mode, ScrollbarMode::Hover | ScrollbarMode::Always);
            let next_hover = if modal_open || !allow_hover {
                None
            } else {
                axes.iter()
                    .find(|a| contains_inclusive(a.hit_bounds, event.position))
                    .map(|a| a.axis)
            };
            if next_hover != st.hovered_axis {
                st.hovered_axis = next_hover;
                if next_hover.is_some() {
                    st.last_scroll_at = Some(Instant::now());
                }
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
                st.last_scroll_at = Some(Instant::now());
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
    use gpui_kit::{Edges, Tiling};

    #[test]
    fn track_hit_includes_exact_right_edge_and_slop_when_tiled() {
        let exclusion = compute_resize_exclusion(
            Decorations::Client {
                tiling: Tiling {
                    top: true,
                    bottom: true,
                    left: true,
                    right: true,
                },
            },
            true,
            size(px(1000.), px(700.)),
            Edges::all(px(0.)),
        );
        assert!(exclusion.allow_right_slop);
        assert_eq!(exclusion.right_limit, None);

        let viewport = Bounds::new(point(px(0.), px(0.)), size(px(1000.), px(700.)));
        let hit = compute_vertical_hit_bounds(viewport, px(4.), px(500.), px(10.), exclusion);
        assert!(contains_inclusive(hit, point(px(999.), px(200.))));
        assert!(contains_inclusive(hit, point(px(1000.), px(200.))));
        assert!(contains_inclusive(hit, point(px(1004.), px(200.))));
        assert!(!contains_inclusive(hit, point(px(980.), px(200.))));
    }

    #[test]
    fn unmaximized_window_excludes_resize_border_from_scrollbar_hits() {
        let shadow = px(20.);
        let window_size = size(px(1040.), px(740.));
        let exclusion = compute_resize_exclusion(
            Decorations::Client {
                tiling: Tiling::default(),
            },
            true,
            window_size,
            Edges::all(shadow),
        );
        assert!(!exclusion.allow_right_slop);
        assert!(!exclusion.allow_bottom_slop);
        // inner_right = 1040 - 20 = 1020; resize zone starts at 1016; guard puts limit at 1015.5.
        assert_eq!(exclusion.right_limit, Some(px(1015.5)));
        assert_eq!(exclusion.bottom_limit, Some(px(715.5)));

        // Editor viewport sits 1px inside the frame border (right = 1019, bottom = 719).
        let viewport = Bounds::new(point(px(21.), px(67.)), size(px(998.), px(652.)));
        let v_hit = compute_vertical_hit_bounds(viewport, px(71.), px(691.), px(10.), exclusion);
        // Resize cursor zone [1016..=1024] must NOT be hit by scrollbar.
        assert!(!contains_inclusive(v_hit, point(px(1016.), px(200.))));
        assert!(!contains_inclusive(v_hit, point(px(1019.), px(200.))));
        assert!(!contains_inclusive(v_hit, point(px(1020.), px(200.))));
        // Inner track [1001..=1015.5] stays clickable for scrollbar drags.
        assert!(contains_inclusive(v_hit, point(px(1010.), px(200.))));

        let h_hit = compute_horizontal_hit_bounds(viewport, px(25.), px(999.), exclusion);
        // Bottom resize cursor zone [716..=724] must NOT be hit by horizontal scrollbar.
        assert!(!contains_inclusive(h_hit, point(px(500.), px(716.))));
        assert!(!contains_inclusive(h_hit, point(px(500.), px(719.))));
        assert!(contains_inclusive(h_hit, point(px(500.), px(710.))));
    }

    #[test]
    fn scrolling_mode_hides_until_scroll_and_fades_after_idle() {
        let t0 = Instant::now();
        let idle = Duration::from_millis(650);

        // Fresh file open: no scroll yet -> hidden.
        assert!(!wants_scrollbar_visible(
            ScrollbarMode::Scrolling,
            false,
            false,
            false,
            None,
            idle,
            t0
        ));
        // Hovering edge while hidden does NOT pop up scrollbar in Scrolling mode.
        assert!(!wants_scrollbar_visible(
            ScrollbarMode::Scrolling,
            true,
            false,
            false,
            None,
            idle,
            t0
        ));
        // Scrolling reveals it immediately.
        assert!(wants_scrollbar_visible(
            ScrollbarMode::Scrolling,
            false,
            false,
            false,
            Some(t0),
            idle,
            t0 + Duration::from_millis(100)
        ));
        // Hovering while visible keeps it visible even past idle.
        assert!(wants_scrollbar_visible(
            ScrollbarMode::Scrolling,
            true,
            false,
            true,
            Some(t0),
            idle,
            t0 + Duration::from_secs(2)
        ));
        // After idle without hover or drag -> hides.
        assert!(!wants_scrollbar_visible(
            ScrollbarMode::Scrolling,
            false,
            false,
            true,
            Some(t0),
            idle,
            t0 + Duration::from_millis(700)
        ));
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

    #[test]
    fn editor_bottom_fade_alpha_reflects_remaining_overflow() {
        // Content fits in viewport -> hidden.
        assert_eq!(editor_bottom_fade_alpha(400.0, 500.0, 0.0), 0.0);
        assert_eq!(editor_bottom_fade_alpha(500.5, 500.0, 0.0), 0.0);

        // Overflowing at top -> full opacity.
        assert_eq!(editor_bottom_fade_alpha(800.0, 500.0, 0.0), 1.0);

        // Halfway through the final fade band -> proportional opacity.
        let alpha = editor_bottom_fade_alpha(800.0, 500.0, -284.0);
        assert!((alpha - 0.5).abs() < 1e-4, "expected ~0.5, got {alpha}");

        // At bottom or overscrolled past bottom -> hidden.
        assert_eq!(editor_bottom_fade_alpha(800.0, 500.0, -300.0), 0.0);
        assert_eq!(editor_bottom_fade_alpha(800.0, 500.0, -320.0), 0.0);

        // Non-finite inputs fail closed to hidden.
        assert_eq!(editor_bottom_fade_alpha(f64::NAN, 500.0, 0.0), 0.0);
    }
}
