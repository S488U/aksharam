use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::label::Label;
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::{
    App, ElementId, Entity, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};

type ResetHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// Reusable Settings slider control with a fixed-width value readout and optional Reset action.
#[derive(IntoElement)]
pub struct SettingSlider {
    reset_id: ElementId,
    state: Entity<SliderState>,
    value_label: SharedString,
    accessibility_label: SharedString,
    width: Pixels,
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
            value_label: value_label.into(),
            accessibility_label: SharedString::default(),
            width: px(160.),
            on_reset: None,
        }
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
        let muted = cx.theme().muted_foreground;
        h_flex()
            .gap_2p5()
            .items_center()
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
            .child(
                div().w(self.width).child(
                    Slider::new(&self.state)
                        .horizontal()
                        .when(!self.accessibility_label.is_empty(), |s| {
                            s.accessibility_label(self.accessibility_label)
                        }),
                ),
            )
            .child(
                div()
                    .w(px(46.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(Label::new(self.value_label).text_sm().text_color(muted)),
            )
    }
}
