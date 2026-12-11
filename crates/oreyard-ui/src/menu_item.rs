//! A menu that switches what's next to it, like the one in the settings. A grey mark glides to
//! the line that's picked.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::control::Control;
use crate::glide::glide_column;
use crate::{Icon, IconName, Theme};

type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// One line of a menu.
pub struct MenuItem {
    icon: IconName,
    label: SharedString,
}

impl MenuItem {
    pub fn new(icon: IconName, label: impl Into<SharedString>) -> MenuItem {
        MenuItem {
            icon,
            label: label.into(),
        }
    }
}

/// Lines in groups, one of them picked. They're counted from the first line of the first
/// group: `picked` and `on_pick` use that number.
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    picked: usize,
    groups: Vec<(SharedString, Vec<MenuItem>)>,
    on_pick: Option<OnPick>,
}

impl Menu {
    pub fn new(id: impl Into<ElementId>, picked: usize) -> Menu {
        Menu {
            id: id.into(),
            picked,
            groups: Vec::new(),
            on_pick: None,
        }
    }

    /// Adds a group of lines under a small title.
    pub fn group(
        mut self,
        title: impl Into<SharedString>,
        items: impl IntoIterator<Item = MenuItem>,
    ) -> Menu {
        self.groups
            .push((title.into(), items.into_iter().collect()));
        self
    }

    pub fn on_pick(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Menu {
        self.on_pick = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let mut lines: Vec<AnyElement> = Vec::new();
        // Which of `lines`, titles included, the picked one is.
        let mut marked = None;
        let mut index = 0;
        for (number, (title, items)) in self.groups.into_iter().enumerate() {
            lines.push(
                div()
                    .when(number > 0, |title| title.pt_4())
                    .px_3()
                    .pb_1()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(theme.muted_foreground)
                    .child(title)
                    .into_any_element(),
            );
            for item in items {
                let picked = index == self.picked;
                if picked {
                    marked = Some(lines.len());
                }
                lines.push(line(&self.id, item, index, picked, &self.on_pick, &theme));
                index += 1;
            }
        }
        glide_column(
            self.id,
            lines,
            marked,
            theme.selected,
            theme.radius_small,
            window,
            cx,
        )
        .gap_1()
    }
}

fn line(
    menu: &ElementId,
    item: MenuItem,
    index: usize,
    picked: bool,
    on_pick: &Option<OnPick>,
    theme: &Theme,
) -> AnyElement {
    let color = match picked {
        true => theme.foreground,
        false => theme.muted_foreground,
    };
    let (wash, bright) = (theme.hover, theme.foreground);
    div()
        .id((menu.clone(), item.label.clone()))
        .h(px(36.))
        .flex_none()
        .px_3()
        .flex()
        .items_center()
        .gap_3()
        .rounded(theme.radius_small)
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        // Also the picked one, so that it keeps the keyboard.
        .control(theme)
        .hover(move |style| match picked {
            true => style,
            false => style.bg(wash).text_color(bright),
        })
        .child(Icon::new(item.icon))
        .child(div().min_w_0().truncate().child(item.label))
        .when_some(on_pick.clone(), |line, on_pick| {
            line.on_click(move |_event, window, cx| on_pick(index, window, cx))
        })
        .into_any_element()
}
