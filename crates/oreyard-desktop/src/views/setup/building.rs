//! Building: which step it's at and how far that is. The morning that comes in behind it shows
//! how far the whole is.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, ElementId, FontWeight,
    SpringAnimation, div, prelude::*, pulsating_between, px, relative,
};
use oreyard_ui::{Button, GLIDE, Theme, status_dot};

use super::scene::Space;
use super::{Setup, StepState, Version};
use crate::servers::Status;
use crate::views::Page;
use crate::views::land::TALL;

/// From the grass up to over your name.
const YOU: f32 = TALL + 6. + 24.;
const CARD: f32 = 440.;

/// One step, in words, and how far it is.
/// How many seconds a step that can't say how far it is takes to seem two thirds done.
const CREEP: f32 = 25.;

struct Stride {
    words: String,
    state: StepState,
}

impl StepState {
    /// From 0 to 1.
    fn share(self) -> f32 {
        match self {
            StepState::Waiting | StepState::Doing(None) => 0.,
            StepState::Doing(Some(percent)) => f32::from(percent) / 100.,
            StepState::Done => 1.,
        }
    }
}

impl Setup {
    /// Every step there is.
    fn strides(&self, cx: &App) -> Vec<Stride> {
        let [download, copy, java, owner] = self.steps;
        let servers = self.servers.read(cx);
        let entry = self.server.as_deref().and_then(|name| servers.entry(name));
        let brought = self.world_to_bring().is_some();
        let stride = |words: &str, state| Stride {
            words: words.to_string(),
            state,
        };
        let download_words = match &self.version {
            Version::Found { version, .. } => format!("Downloading Minecraft {version}"),
            _ => "Downloading Minecraft".to_string(),
        };
        let open = if brought {
            "Opening your world"
        } else {
            "Creating your world"
        };
        let opening = match entry.map(|entry| (&entry.status, entry.startup)) {
            Some((Status::Preparing(_), _)) => stride(open, StepState::Doing(None)),
            Some((_, Some((words, percent)))) => stride(words, StepState::Doing(Some(percent))),
            Some(_) if self.started(cx) => stride(open, StepState::Doing(None)),
            _ => stride(open, StepState::Waiting),
        };
        let mut strides = vec![stride(&download_words, download)];
        if brought {
            strides.push(stride("Copying your world", copy));
        }
        strides.push(stride("Getting Java", java));
        strides.push(stride("Making you the admin", owner));
        strides.push(opening);
        strides
    }

    /// The server itself is starting: there's no way back now.
    fn started(&self, cx: &App) -> bool {
        let servers = self.servers.read(cx);
        let entry = self.server.as_deref().and_then(|name| servers.entry(name));
        entry.is_some_and(|entry| entry.is_ours())
    }

    /// How far the whole is, from 0 to 1, for the morning to come in: how many of its steps
    /// are done. A step that can't say how far it is still moves a little all the time (never
    /// more than most of the way), so that nothing ever looks stuck.
    pub(super) fn progress(&self, cx: &App) -> f32 {
        let strides = self.strides(cx);
        let now = strides
            .iter()
            .position(|stride| stride.state != StepState::Done);
        let mut since = self.step_since.borrow_mut();
        let started = match (&*since, now) {
            (Some((step, started)), Some(now)) if *step == now => *started,
            (_, Some(now)) => since.insert((now, Instant::now())).1,
            (_, None) => Instant::now(),
        };
        let creeping = |share: f32| {
            let seconds = started.elapsed().as_secs_f32();
            share.max(0.85 * (1. - (-seconds / CREEP).exp()))
        };
        let done: f32 = strides
            .iter()
            .enumerate()
            .map(|(index, stride)| match stride.state {
                StepState::Done => 1.,
                state if Some(index) == now => creeping(state.share()),
                state => state.share(),
            })
            .sum();
        done / strides.len() as f32
    }

    pub(super) fn building(&self, space: &Space, cx: &mut Context<Setup>) -> AnyElement {
        let theme = *Theme::of(cx);
        let sky = theme.sky;
        let small = space.small();
        let (size, line) = if small { (24., 32.) } else { (40., 48.) };
        let heading = match self.world_to_bring().is_some() {
            true => format!("Bringing {}", self.title),
            false => format!("Building {}", self.title),
        };
        let started = self.started(cx);
        let cancel = (!started && self.error.is_none()).then(|| {
            Button::new("cancel", "Cancel")
                .on_sky(sky)
                .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| setup.cancel_build(cx)))
        });
        let body = match self.error.clone() {
            Some(error) => self.went_wrong(error, &theme, cx),
            None => self.going_on(&theme, cx),
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(self.sky(space) - YOU))
            .px(px(space.side()))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(if small { 16. } else { 24. }))
            .text_color(sky.foreground)
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(px(size))
                    .line_height(px(line))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(heading),
            )
            .child(
                div()
                    .w(px(CARD))
                    .p_5()
                    .rounded(theme.radius_panel)
                    .border_1()
                    .border_color(sky.line)
                    .bg(sky.panel)
                    .child(body),
            )
            // Its room stays when it goes.
            .when(self.error.is_none(), |page| {
                page.child(div().h(px(36.)).children(cancel))
            })
            .into_any_element()
    }

    /// The step it's at, and a bar with a part for every step.
    fn going_on(&self, theme: &Theme, cx: &App) -> AnyElement {
        let sky = theme.sky;
        let strides = self.strides(cx);
        let now = strides
            .iter()
            .find(|stride| stride.state != StepState::Done)
            .or(strides.last());
        let words = now.map(|stride| stride.words.clone()).unwrap_or_default();
        let percent = now.and_then(|stride| match stride.state {
            StepState::Doing(Some(percent)) => Some(format!("{percent}%")),
            _ => None,
        });
        let parts = strides.iter().enumerate().map(|(index, stride)| {
            let fill = div().h_full().rounded_full().bg(theme.primary);
            let part = div().flex_1().h(px(8.)).rounded_full().bg(sky.selected);
            let id = |what: &'static str| ElementId::from((what, index));
            match stride.state {
                // It can't say how far it is: it glows, so that it's seen to be alive.
                StepState::Doing(None) => part.child(
                    fill.w_full().with_animation(
                        id("glow"),
                        Animation::new(Duration::from_millis(1600))
                            .repeat()
                            .with_max_fps(30.)
                            .with_easing(pulsating_between(0.2, 0.6)),
                        |fill, t| fill.opacity(t),
                    ),
                ),
                state => part.child(
                    fill.with_spring(
                        id("fill"),
                        SpringAnimation::new(GLIDE)
                            .to(state.share())
                            .with_epsilon(0.002),
                        |fill, share: f32| fill.w(relative(share.clamp(0., 1.))),
                    ),
                ),
            }
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap_3()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().min_w_0().truncate().child(words))
                    .children(
                        percent
                            .map(|percent| div().flex_none().text_color(sky.muted).child(percent)),
                    ),
            )
            .child(div().flex().gap_1().children(parts))
            .into_any_element()
    }

    /// What went wrong, and the ways on.
    fn went_wrong(&self, error: String, theme: &Theme, cx: &mut Context<Setup>) -> AnyElement {
        // Its console has something to say once the world is there.
        let servers = self.servers.read(cx);
        let name = self.server.clone();
        let name = name.filter(|name| servers.entry(name).is_some());
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(div().pt(px(6.)).child(status_dot(theme.danger)))
                    .child(div().min_w_0().child(error)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(Button::new("try-again", "Back").primary().on_click(
                        cx.listener(|setup, _: &ClickEvent, _, cx| setup.cancel_build(cx)),
                    ))
                    .children(name.map(|name| {
                        Button::new("open-server", "Open the console").on_click(cx.listener(
                            move |setup, _: &ClickEvent, _, cx| {
                                setup.close(Some((name.clone(), Page::Console)), cx);
                            },
                        ))
                    })),
            )
            .into_any_element()
    }
}
