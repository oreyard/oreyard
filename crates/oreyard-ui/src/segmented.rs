//! A row of choices where exactly one is picked, like Peaceful / Easy / Normal / Hard.

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::Theme;
use crate::control::Control;
use crate::glide::glide_row;

type OnSelect = std::rc::Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static>;

/// Choices side by side, with a grey mark that glides to the picked one. `on_select` gets
/// the index clicked.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    labels: Vec<SharedString>,
    selected: Option<usize>,
    disabled: bool,
    on_select: Option<OnSelect>,
}

impl Segmented {
    pub fn new(
        id: impl Into<ElementId>,
        labels: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: Option<usize>,
    ) -> Segmented {
        Segmented {
            id: id.into(),
            labels: labels.into_iter().map(Into::into).collect(),
            selected,
            disabled: false,
            on_select: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Segmented {
        self.disabled = disabled;
        self
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Segmented {
        self.on_select = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let disabled = self.disabled;
        let items = self
            .labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let picked = self.selected == Some(index);
                let on_select = self.on_select.clone().filter(|_| !picked && !disabled);
                div()
                    .id((self.id.clone(), SharedString::from(index.to_string())))
                    .flex_1()
                    .h(px(30.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .text_color(match picked {
                        true => theme.foreground,
                        false => theme.muted_foreground,
                    })
                    .when_some(on_select, |choice, on_select| {
                        choice
                            .control(&theme)
                            .hover(move |style| style.text_color(theme.foreground))
                            .on_click(move |event, window, cx| on_select(index, event, window, cx))
                    })
                    .child(label)
                    .into_any_element()
            })
            .collect();
        div()
            .p(px(3.))
            .rounded(theme.radius_small)
            .border_1()
            .border_color(theme.border)
            .bg(theme.hover)
            .when(disabled, |row| row.opacity(0.5))
            .child(glide_row(
                self.id,
                items,
                self.selected,
                theme.selected,
                px(7.),
                window,
                cx,
            ))
    }
}
