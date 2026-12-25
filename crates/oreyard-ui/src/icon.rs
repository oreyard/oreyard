//! Small pictures: the icons on buttons, and the Oreyard diamond.

use gpui::{App, Hsla, Pixels, Window, prelude::*, px, svg};

/// Every icon the app has. Each is an SVG in `assets/icons/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconName {
    /// A box: a backup.
    Archive,
    Bolt,
    Check,
    /// Made by itself, at some moment.
    Clock,
    /// Google Drive: only there.
    Cloud,
    /// In Google Drive.
    CloudCheck,
    /// Couldn't go to Google Drive.
    CloudCross,
    /// Going up to Google Drive.
    CloudUp,
    Copy,
    /// No: closes something, or says it failed.
    Cross,
    Diamond,
    Download,
    Eye,
    File,
    Folder,
    Game,
    /// The world: reachable from anywhere.
    Globe,
    /// A question mark.
    Help,
    Image,
    Info,
    Out,
    Person,
    Phone,
    Play,
    Plus,
    Server,
    /// Safe: the world is backed up.
    Shield,
    /// Not safe yet.
    ShieldEmpty,
    Star,
    Stop,
    Trash,
    /// Back to how it was.
    Undo,
    /// Notifications.
    Bell,
    /// What people say.
    Chat,
    Down,
    /// More.
    Dots,
    /// The Enter key.
    Enter,
    Home,
    /// Back.
    Left,
    /// How Oreyard looks.
    Palette,
    /// Friends.
    People,
    /// Again.
    Refresh,
    /// Opens something.
    Right,
    Send,
    /// Settings.
    Sliders,
    /// The world is on: day in the game.
    Sun,
    /// The world is off: night.
    Moon,
    /// The console.
    Terminal,
    /// Only the people at home can reach it.
    Wifi,
    Search,
    Compass,
}

impl IconName {
    fn path(self) -> &'static str {
        match self {
            IconName::Archive => "icons/archive.svg",
            IconName::Bolt => "icons/bolt.svg",
            IconName::Check => "icons/check.svg",
            IconName::Clock => "icons/clock.svg",
            IconName::Cloud => "icons/cloud.svg",
            IconName::CloudCheck => "icons/cloud-check.svg",
            IconName::CloudCross => "icons/cloud-cross.svg",
            IconName::CloudUp => "icons/cloud-up.svg",
            IconName::Copy => "icons/copy.svg",
            IconName::Cross => "icons/cross.svg",
            IconName::Diamond => "icons/diamond.svg",
            IconName::Download => "icons/download.svg",
            IconName::Eye => "icons/eye.svg",
            IconName::File => "icons/file.svg",
            IconName::Folder => "icons/folder.svg",
            IconName::Game => "icons/game.svg",
            IconName::Globe => "icons/globe.svg",
            IconName::Help => "icons/help.svg",
            IconName::Image => "icons/image.svg",
            IconName::Info => "icons/info.svg",
            IconName::Out => "icons/out.svg",
            IconName::Person => "icons/person.svg",
            IconName::Phone => "icons/phone.svg",
            IconName::Play => "icons/play.svg",
            IconName::Plus => "icons/plus.svg",
            IconName::Server => "icons/server.svg",
            IconName::Shield => "icons/shield.svg",
            IconName::ShieldEmpty => "icons/shield-empty.svg",
            IconName::Star => "icons/star.svg",
            IconName::Stop => "icons/stop.svg",
            IconName::Trash => "icons/trash.svg",
            IconName::Undo => "icons/undo.svg",
            IconName::Bell => "icons/bell.svg",
            IconName::Chat => "icons/chat.svg",
            IconName::Down => "icons/down.svg",
            IconName::Dots => "icons/dots.svg",
            IconName::Enter => "icons/enter.svg",
            IconName::Home => "icons/home.svg",
            IconName::Left => "icons/left.svg",
            IconName::Palette => "icons/palette.svg",
            IconName::People => "icons/people.svg",
            IconName::Refresh => "icons/refresh.svg",
            IconName::Right => "icons/right.svg",
            IconName::Send => "icons/send.svg",
            IconName::Sliders => "icons/sliders.svg",
            IconName::Terminal => "icons/terminal.svg",
            IconName::Wifi => "icons/wifi.svg",
            IconName::Search => "icons/search.svg",
            IconName::Compass => "icons/compass.svg",
            IconName::Sun => "icons/sun.svg",
            IconName::Moon => "icons/moon.svg",
        }
    }
}

/// An icon, in the text colour unless given one. GPUI draws an SVG as a shape and paints it
/// in one colour, so one file serves every colour.
#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: Pixels,
    color: Option<Hsla>,
}

impl Icon {
    pub fn new(name: IconName) -> Icon {
        Icon {
            name,
            size: px(16.),
            color: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Icon {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Icon {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        svg()
            .path(self.name.path())
            .size(self.size)
            .flex_none()
            .text_color(color)
    }
}
