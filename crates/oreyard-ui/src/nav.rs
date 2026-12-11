//! The pages of a world, in one pill that lies on the land: Home, Friends, Chat…

use std::rc::Rc;

use gpui::{App, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::control::Control;
use crate::glide::glide_row;
use crate::{Sky, Theme};

type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// One page in the pill.
pub struct NavItem {
    label: SharedString,
    dot: bool,
    count: usize,
}

impl NavItem {
    pub fn new(label: impl Into<SharedString>) -> NavItem {
        NavItem {
            label: label.into(),
            dot: false,
            count: 0,
        }
    }

    /// A red dot: something in there wants a look.
    pub fn dot(mut self, dot: bool) -> NavItem {
        self.dot = dot;
        self
    }

    /// How many new things there are in there.
    pub fn count(mut self, count: usize) -> NavItem {
        self.count = count;
        self
    }
}

/// `picked` is the page that's open; `on_pick` gets the index of the one clicked.
#[derive(IntoElement)]
pub struct Nav {
    id: ElementId,
    items: Vec<NavItem>,
    picked: usize,
    sky: Sky,
    tight: bool,
    on_pick: Option<OnPick>,
}

impl Nav {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = NavItem>,
        picked: usize,
        sky: Sky,
    ) -> Nav {
        Nav {
            id: id.into(),
            items: items.into_iter().collect(),
            picked,
            sky,
            tight: false,
            on_pick: None,
        }
    }

    /// Less room around the words, for a small window.
    pub fn tight(mut self, tight: bool) -> Nav {
        self.tight = tight;
        self
    }

    pub fn on_pick(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Nav {
        self.on_pick = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Nav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let (sky, picked) = (self.sky, self.picked);
        let items = self
            .items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let on = index == picked;
                let on_pick = self.on_pick.clone();
                div()
                    .id((self.id.clone(), item.label.clone()))
                    .h(px(36.))
                    .px(px(if self.tight { 9. } else { 13. }))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(theme.radius_small)
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .text_color(if on { sky.foreground } else { sky.muted })
                    .control(&theme)
                    .hover(move |style| style.text_color(sky.foreground))
                    .child(item.label)
                    .when(item.dot, |item| {
                        item.child(div().size(px(7.)).rounded_full().bg(theme.danger))
                    })
                    .when(item.count > 0, |label| {
                        label.child(
                            div()
                                .min_w(px(18.))
                                .px(px(5.))
                                .rounded_full()
                                .bg(sky.selected)
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .text_center()
                                .text_color(sky.foreground)
                                .child(item.count.to_string()),
                        )
                    })
                    .when_some(on_pick, |item, on_pick| {
                        item.on_click(move |_event, window, cx| on_pick(index, window, cx))
                    })
                    .into_any_element()
            })
            .collect();
        let row = glide_row(
            self.id,
            items,
            Some(picked),
            sky.selected,
            theme.radius_small,
            window,
            cx,
        );
        div()
            .flex_none()
            .p(px(5.))
            .rounded(theme.radius)
            .border_1()
            .border_color(sky.line)
            .bg(sky.panel)
            .child(row)
    }
}
