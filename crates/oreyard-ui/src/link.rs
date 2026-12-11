//! A text link: "Back up now", "Show older versions", "← Back".

use gpui::{
    App, ClickEvent, Div, ElementId, FontWeight, Stateful, StyleRefinement, Window, div,
    prelude::*, px,
};

use crate::control::Control;
use crate::{Icon, IconName, Theme};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Text that does something when clicked. Bright by default; `.quiet()` is grey, for the way
/// back. Layout methods (`.pt_2()`, …) work as on a `div`.
#[derive(IntoElement)]
pub struct Link {
    base: Stateful<Div>,
    label: String,
    icon: Option<IconName>,
    quiet: bool,
    small: bool,
    disabled: bool,
    on_click: Option<OnClick>,
}

impl Link {
    pub fn new(id: impl Into<ElementId>, label: impl Into<String>) -> Link {
        Link {
            base: div().id(id),
            label: label.into(),
            icon: None,
            quiet: false,
            small: false,
            disabled: false,
            on_click: None,
        }
    }

    /// Grey, turning white under the mouse: for "← Back" and "Cancel".
    pub fn quiet(mut self) -> Link {
        self.quiet = true;
        self
    }

    /// A size smaller, for links in a card's title row.
    pub fn small(mut self) -> Link {
        self.small = true;
        self
    }

    /// An icon before the text.
    pub fn icon(mut self, icon: IconName) -> Link {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Link {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Link {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl Styled for Link {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Link {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let (color, hover) = match (self.disabled, self.quiet) {
            (true, _) => (theme.muted_foreground, theme.muted_foreground),
            (false, true) => (theme.muted_foreground, theme.foreground),
            (false, false) => (theme.foreground, theme.muted_foreground),
        };
        let link = self
            .base
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(if self.small { 12. } else { 14. }))
            .font_weight(FontWeight::MEDIUM)
            .rounded(px(6.))
            .text_color(color)
            .children(
                self.icon
                    .map(|icon| Icon::new(icon).size(px(16.)).color(color)),
            )
            .child(self.label);
        match self.on_click {
            Some(on_click) if !self.disabled => link
                .control(&theme)
                .hover(move |style| style.text_color(hover))
                .on_click(on_click),
            _ => link,
        }
    }
}
