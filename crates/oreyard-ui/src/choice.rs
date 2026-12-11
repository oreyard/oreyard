//! A card to pick, one of a few side by side: "Paper" or "Vanilla".

use gpui::{AnyElement, App, ClickEvent, ElementId, FontWeight, Window, div, prelude::*, px};

use crate::Theme;
use crate::control::Control;

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A card with a round mark, a title and a line under it. The picked one has an orange
/// border and a filled mark. The caller keeps which one is picked.
#[derive(IntoElement)]
pub struct ChoiceCard {
    id: ElementId,
    title: String,
    text: String,
    picture: Option<AnyElement>,
    selected: bool,
    on_click: Option<OnClick>,
}

impl ChoiceCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<String>) -> ChoiceCard {
        ChoiceCard {
            id: id.into(),
            title: title.into(),
            text: String::new(),
            picture: None,
            selected: false,
            on_click: None,
        }
    }

    /// The line under the title.
    pub fn text(mut self, text: impl Into<String>) -> ChoiceCard {
        self.text = text.into();
        self
    }

    /// A small picture, before the title.
    pub fn picture(mut self, picture: impl IntoElement) -> ChoiceCard {
        self.picture = Some(picture.into_any_element());
        self
    }

    pub fn selected(mut self, selected: bool) -> ChoiceCard {
        self.selected = selected;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> ChoiceCard {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ChoiceCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let on = self.selected;
        let mark = div()
            // On the title's line; next to a picture, in the middle.
            .when(self.picture.is_none(), |mark| mark.mt(px(2.)))
            .size(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(if on {
                theme.foreground
            } else {
                theme.muted_foreground
            })
            .when(on, |mark| {
                mark.child(div().size(px(8.)).rounded_full().bg(theme.foreground))
            });
        let card = div()
            .id(self.id)
            .flex_1()
            .min_w_0()
            .flex()
            .gap_3()
            .p(px(14.))
            .rounded(theme.radius)
            .border_1()
            .border_color(if on { theme.ring } else { theme.border })
            .when(on, |card| card.bg(theme.selected))
            .when(!on, |card| card.hover(move |style| style.bg(theme.hover)))
            .control(&theme)
            .when(self.picture.is_some(), |card| card.items_center())
            .child(mark)
            .children(self.picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title),
                    )
                    .when(!self.text.is_empty(), |body| {
                        body.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.muted_foreground)
                                .child(self.text),
                        )
                    }),
            );
        match self.on_click {
            Some(on_click) => card.on_click(on_click),
            None => card,
        }
    }
}
