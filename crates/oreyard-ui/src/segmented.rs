//! A row of choices where exactly one is picked, like Peaceful / Easy / Normal / Hard.

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::Theme;

type OnSelect = std::rc::Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static>;

/// Choices side by side; the picked one is orange. `on_select` gets the index clicked.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    labels: Vec<SharedString>,
    selected: Option<usize>,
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
            on_select: None,
        }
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx).clone();
        let id = self.id;
        div()
            .flex()
            .p(px(3.))
            .gap(px(3.))
            .rounded(theme.radius_small)
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .children(self.labels.into_iter().enumerate().map(|(index, label)| {
                let picked = self.selected == Some(index);
                let on_select = self.on_select.clone();
                let hover = theme.surface_raised;
                div()
                    .id((id.clone(), SharedString::from(index.to_string())))
                    .flex_1()
                    .flex()
                    .justify_center()
                    .px_3()
                    .py(px(7.))
                    .rounded(px(6.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(picked, |choice| {
                        choice.bg(theme.accent).text_color(theme.accent_text)
                    })
                    .when(!picked, |choice| {
                        choice
                            .text_color(theme.text_muted)
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                    })
                    .when_some(on_select.filter(|_| !picked), |choice, on_select| {
                        choice
                            .on_click(move |event, window, cx| on_select(index, event, window, cx))
                    })
                    .child(label)
            }))
    }
}
