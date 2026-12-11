//! One line of a menu that switches what's next to it, like "Game" in the settings.

use gpui::{App, ClickEvent, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::control::Control;
use crate::{Icon, IconName, Theme};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// `MenuItem::new("game", IconName::Game, "Game", true)`: the picked one is lit, with a
/// bright icon. The caller keeps which one is picked.
#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    selected: bool,
    on_click: Option<OnClick>,
}

impl MenuItem {
    pub fn new(
        id: impl Into<ElementId>,
        icon: IconName,
        label: impl Into<SharedString>,
        selected: bool,
    ) -> MenuItem {
        MenuItem {
            id: id.into(),
            icon,
            label: label.into(),
            selected,
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> MenuItem {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let (icon, text, weight) = match self.selected {
            true => (theme.foreground, theme.foreground, FontWeight::MEDIUM),
            false => (
                theme.muted_foreground,
                theme.muted_foreground,
                FontWeight::MEDIUM,
            ),
        };
        let (lit, hover) = (theme.selected, theme.hover);
        let item = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(36.))
            .px(px(12.))
            .rounded(px(10.))
            .text_sm()
            .font_weight(weight)
            .text_color(text)
            .when(self.selected, |item| item.bg(lit))
            .when(!self.selected, |item| {
                item.control(&theme).hover(move |style| style.bg(hover))
            })
            .child(Icon::new(self.icon).size(px(16.)).color(icon))
            .child(self.label);
        match self.on_click {
            Some(on_click) if !self.selected => item.on_click(on_click),
            _ => item,
        }
    }
}
