use gpui_kit::base::slider::{
    Slider as BaseSlider, SliderIndicator, SliderThumb, SliderTrack,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::label::Label;
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::{
    AnyElement, App, Axis, ElementId, Entity, Hsla, IntoElement, ParentElement as _, Pixels,
    RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder as _, px, relative,
};

type ResetHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// Reusable slider control with optional left label, custom gradient track,
/// live thumb tint (without a loud focus ring), fixed-width value readout, and Reset action.
#[derive(IntoElement)]
pub struct SettingSlider {
    reset_id: ElementId,
    state: Entity<SliderState>,
    label: Option<SharedString>,
    label_width: Pixels,
    value_label: SharedString,
    value_width: Pixels,
    accessibility_label: SharedString,
    width: Option<Pixels>,
    track: Option<AnyElement>,
    thumb_color: Option<Hsla>,
    on_reset: Option<ResetHandler>,
}

impl SettingSlider {
    pub fn new(
        reset_id: impl Into<ElementId>,
        state: &Entity<SliderState>,
        value_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            reset_id: reset_id.into(),
            state: state.clone(),
            label: None,
            label_width: px(42.),
            value_label: value_label.into(),
            value_width: px(46.),
            accessibility_label: SharedString::default(),
            width: Some(px(160.)),
            track: None,
            thumb_color: None,
            on_reset: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn label_width(mut self, width: Pixels) -> Self {
        self.label_width = width;
        self
    }

    pub fn value_width(mut self, width: Pixels) -> Self {
        self.value_width = width;
        self
    }

    /// Expands the slider track to fill all available horizontal space.
    pub fn full_width(mut self) -> Self {
        self.width = None;
        self
    }

    /// Replaces the default solid bar with a custom track element (e.g. a color gradient)
    /// rendered with a headless thumb free of loud accent focus rings.
    pub fn track(mut self, track: impl IntoElement) -> Self {
        self.track = Some(track.into_any_element());
        self
    }

    /// Tints the slider thumb (useful for live color previews).
    pub fn thumb_color(mut self, color: Hsla) -> Self {
        self.thumb_color = Some(color);
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = label.into();
        self
    }

    pub fn on_reset(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reset = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for SettingSlider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;

        let slider_container = if let Some(track) = self.track {
            let pct = self.state.read(cx).percentage().end.clamp(0.0, 1.0);
            let thumb_fill = self.thumb_color.unwrap_or(theme.foreground);
            let thumb_border = if theme.mode.is_dark() {
                gpui_kit::hsla(0.0, 0.0, 1.0, 0.92)
            } else {
                gpui_kit::hsla(0.0, 0.0, 0.1, 0.85)
            };

            div()
                .relative()
                .flex()
                .items_center()
                .cursor_pointer()
                .when_some(self.width, |d, w| d.w(w).flex_shrink_0())
                .when(self.width.is_none(), |d| d.flex_1().min_w_0())
                .child(
                    BaseSlider::new(&self.state)
                        .axis(Axis::Horizontal)
                        .w_full()
                        .when(!self.accessibility_label.is_empty(), |s| {
                            s.accessibility_label(self.accessibility_label)
                        })
                        .child(
                            SliderTrack::new(&self.state)
                                .axis(Axis::Horizontal)
                                .relative()
                                .flex()
                                .items_center()
                                .w_full()
                                .h(px(22.))
                                .cursor_pointer()
                                .child(
                                    SliderIndicator::new(&self.state)
                                        .relative()
                                        .w_full()
                                        .h(px(10.))
                                        .flex()
                                        .items_center()
                                        .child(div().w_full().child(track))
                                        .child(
                                            SliderThumb::new(&self.state)
                                                .axis(Axis::Horizontal)
                                                .start(false)
                                                .absolute()
                                                .left(relative(pct))
                                                .top(px(-3.))
                                                .ml(px(-8.))
                                                .size(px(16.))
                                                .rounded_full()
                                                .bg(thumb_fill)
                                                .border_2()
                                                .border_color(thumb_border)
                                                .shadow_sm()
                                                .cursor_pointer(),
                                        ),
                                ),
                        ),
                )
        } else {
            let slider = Slider::new(&self.state)
                .horizontal()
                .when_some(self.thumb_color, |s, c| s.text_color(c))
                .when(!self.accessibility_label.is_empty(), |s| {
                    s.accessibility_label(self.accessibility_label)
                });
            div()
                .relative()
                .flex()
                .items_center()
                .cursor_pointer()
                .when_some(self.width, |d, w| d.w(w).flex_shrink_0())
                .when(self.width.is_none(), |d| d.flex_1().min_w_0())
                .child(slider)
        };

        h_flex()
            .w_full()
            .gap_2p5()
            .items_center()
            .when_some(self.label, |row, label| {
                row.child(
                    div()
                        .w(self.label_width)
                        .flex_shrink_0()
                        .child(Label::new(label).text_xs().text_color(muted)),
                )
            })
            .when_some(self.on_reset, |row, on_reset| {
                row.child(
                    Button::new(self.reset_id)
                        .ghost()
                        .xsmall()
                        .cursor_pointer()
                        .label("Reset")
                        .on_click(move |_, window, cx| on_reset(window, cx)),
                )
            })
            .child(slider_container)
            .child(
                div()
                    .w(self.value_width)
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(Label::new(self.value_label).text_xs().text_color(muted)),
            )
    }
}
