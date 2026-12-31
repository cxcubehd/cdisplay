//! A window that shows one input.

use windows_reactor::*;

use crate::capture::{Capture, Event};
use crate::devices::Device;
use crate::fullscreen::{self, Windowed};
use crate::render::Scaling;
use crate::settings::Options;
use crate::source::Format;
use crate::surface::Surface;
use crate::{checked, icon};

const F11: VirtualKey = VirtualKey(0x7A);

#[derive(Clone, PartialEq)]
pub struct Input {
    pub device: Device,
    /// Called with the device's ID when the window closes.
    pub on_close: Callback<String>,
}

pub enum Message {
    /// The window exists. Holds its handle.
    Opened(isize),
    Capture(Event),
    Resized,
    Moved(WindowPlacement),
    /// The user picked the menu item with this key.
    Picked(Key),
    Pressed(VirtualKey),
    DoubleClicked,
}

/// What the items of the window's menu do.
#[derive(Clone, Copy, Debug)]
enum Command {
    /// Switches to the format at this place in the list.
    Format(usize),
    Scale(Scaling),
    Mute,
    Float,
    FullScreen,
}

impl Command {
    /// The key of the menu item that runs the command.
    fn key(self) -> String {
        format!("{self:?}")
    }
}

pub struct Viewer {
    id: String,
    on_close: Callback<String>,
    options: Options,
    window: isize,
    surface: Option<Surface>,
    capture: Option<Capture>,
    formats: Vec<Format>,
    /// The resolution that the device runs at.
    resolution: String,
    /// Why there is no picture. Shows in place of the video.
    status: String,
    scaling: Scaling,
    muted: bool,
    has_audio: bool,
    float: bool,
    /// Where the window was when it last closed.
    placement: Option<WindowPlacement>,
    /// What to go back to after full screen. `None` while the window is not full screen.
    windowed: Option<Windowed>,
    /// Whether the window was full screen when it last closed.
    reopen_full_screen: bool,
}

impl Component for Viewer {
    type Input = Input;
    type Message = Message;

    fn create(input: &Input, context: &ComponentContext<Self>) -> Self {
        let options = Options::of(&input.device.id);
        _ = context.run_window(|window| Message::Opened(window.as_raw() as isize));
        Self {
            id: input.device.id.clone(),
            on_close: input.on_close.clone(),
            window: 0,
            surface: None,
            capture: None,
            formats: Vec::new(),
            resolution: String::new(),
            status: String::new(),
            scaling: options
                .get("scaling")
                .and_then(|name| Scaling::named(&name))
                .unwrap_or(Scaling::Fit),
            muted: options.is_on("muted"),
            has_audio: false,
            float: false,
            placement: options.get("placement").and_then(|saved| placement_from(&saved)),
            windowed: None,
            reopen_full_screen: options.is_on("fullscreen"),
            options,
        }
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Opened(window) => self.start(window, context),
            Message::Capture(Event::Opened { formats, resolution }) => {
                self.formats = formats;
                self.resolution = resolution;
                self.status.clear();
            }
            Message::Capture(Event::Failed(reason)) => self.status = reason,
            Message::Capture(Event::AudioStarted) => self.has_audio = true,
            Message::Resized => {
                if let Some(surface) = self.surface {
                    _ = surface.cover_parent();
                }
            }
            Message::Moved(placement) => self.moved(placement),
            Message::Picked(key) => {
                let picked = |command: &Command| key.as_str() == Some(&command.key());
                let command = self.commands().find(picked);
                if let Some(command) = command {
                    self.run(command);
                }
            }
            // Escape only leaves full screen.
            Message::Pressed(VirtualKey::ESCAPE) if self.windowed.is_none() => {}
            Message::Pressed(_) | Message::DoubleClicked => self.toggle_full_screen(),
        }
    }

    fn view(&self, input: &Input, context: &mut ViewContext<Self>) -> View {
        context.window_title(input.device.name.as_str());
        let mut visuals = WindowVisuals::new()
            .client_size(960.0, 540.0)
            .theme(WindowTheme::Dark)
            .icon(icon())
            .always_on_top(self.float);
        if let Some(placement) = self.placement {
            visuals = visuals.initial_placement(placement);
        }
        context.window_visuals(visuals);
        context.on_window_size(context.callback(|_: WindowSize| Message::Resized));
        context.on_window_placement(context.callback(Message::Moved));

        // The surface covers this text once frames arrive.
        let status = TextBlock::new()
            .text(&self.status)
            .foreground(Color::rgb(160, 160, 160))
            .text_wrapping(TextWrapping::Wrap)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .margin(24.0);

        let sender = context.sender();
        let on_key = RoutedCallback::new(move |pressed: KeyEventInfo| {
            let handled = pressed.key == VirtualKey::ESCAPE || pressed.key == F11;
            handled && sender.send(Message::Pressed(pressed.key))
        });
        Border::new()
            .background(Color::rgb(0, 0, 0))
            .content(status)
            .is_tab_stop(true)
            .on_preview_key_down(on_key)
            .on_double_tapped(context.callback(|()| Message::DoubleClicked))
            .menu(Menu::new(self.menu(), context.callback(Message::Picked)))
    }
}

impl Viewer {
    /// Puts the surface in the window and starts showing the device in it.
    fn start(&mut self, window: isize, context: &ComponentContext<Self>) {
        self.window = window;
        let Ok(surface) = Surface::create(window) else {
            return;
        };
        // The capture reports from its own threads, through the component's message queue.
        let completion = context.completion();
        let report = move |event| {
            _ = completion.clone().complete_with(move || Message::Capture(event));
        };
        let device = &context.input().device;
        let resolution = self.options.get("format");
        self.capture =
            Some(Capture::start(device, surface, resolution, self.scaling, self.muted, report));
        self.surface = Some(surface);
    }

    /// Saves where the window is. The first call comes as the window opens,
    /// which is the moment to go back to full screen.
    fn moved(&mut self, placement: WindowPlacement) {
        if std::mem::take(&mut self.reopen_full_screen) {
            self.toggle_full_screen();
        } else if self.windowed.is_none() {
            self.options.set("placement", placement_text(placement));
        }
    }

    /// Every command that the menu can hold.
    fn commands(&self) -> impl Iterator<Item = Command> {
        let formats = (0..self.formats.len()).map(Command::Format);
        let scalings = Scaling::ALL.into_iter().map(Command::Scale);
        formats.chain(scalings).chain([Command::Mute, Command::Float, Command::FullScreen])
    }

    fn run(&mut self, command: Command) {
        match command {
            Command::Format(index) => {
                if let (Some(format), Some(capture)) = (self.formats.get(index), &self.capture) {
                    self.options.set("format", format.resolution());
                    capture.set_resolution(format.resolution());
                }
            }
            Command::Scale(scaling) => {
                self.scaling = scaling;
                self.options.set("scaling", scaling.name());
                if let Some(capture) = &self.capture {
                    capture.set_scaling(scaling);
                }
            }
            Command::Mute => {
                self.muted = !self.muted;
                self.options.set("muted", self.muted);
                if let Some(capture) = &self.capture {
                    capture.set_muted(self.muted);
                }
            }
            Command::Float => self.float = !self.float,
            Command::FullScreen => self.toggle_full_screen(),
        }
    }

    fn toggle_full_screen(&mut self) {
        self.windowed = match self.windowed.take() {
            Some(windowed) => {
                windowed.restore(self.window);
                None
            }
            None => fullscreen::enter(self.window),
        };
        self.options.set("fullscreen", self.windowed.is_some());
    }

    /// The menu that opens with a right-click on the video.
    fn menu(&self) -> Vec<MenuItem> {
        let item =
            |command: Command, on, label: &str| MenuItem::item(command.key(), checked(on, label));
        let formats = self.formats.iter().enumerate().map(|(index, format)| {
            let label = format!("{}  ·  {} fps", format.resolution(), format.fps);
            item(Command::Format(index), format.resolution() == self.resolution, &label)
        });
        let scalings = Scaling::ALL
            .into_iter()
            .map(|scaling| item(Command::Scale(scaling), scaling == self.scaling, scaling.name()));
        let full_screen = match self.windowed {
            Some(_) => "Exit Full Screen",
            None => "Enter Full Screen",
        };

        let mut menu = vec![
            // A submenu can't be empty, and the formats are unknown until the device opens.
            match self.formats.is_empty() {
                true => MenuItem::disabled("resolution", checked(false, "Resolution")),
                false => MenuItem::submenu("resolution", checked(false, "Resolution"), formats),
            },
            MenuItem::submenu("scaling", checked(false, "Scaling"), scalings),
            MenuItem::separator("options"),
        ];
        if self.has_audio {
            menu.push(item(Command::Mute, self.muted, "Mute"));
        }
        menu.extend([
            item(Command::Float, self.float, "Float on Top"),
            MenuItem::separator("window"),
            item(Command::FullScreen, false, full_screen),
        ]);
        menu
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.on_close.call(self.id.clone());
    }
}

fn placement_text(placement: WindowPlacement) -> String {
    let WindowPlacement { x, y, width, height, maximized } = placement;
    format!("{x} {y} {width} {height} {maximized}")
}

/// Reads what `placement_text` wrote. Leaves out a placement that a window can't open with.
fn placement_from(text: &str) -> Option<WindowPlacement> {
    let fields: Vec<&str> = text.split(' ').collect();
    let [x, y, width, height, maximized] = fields.as_slice() else {
        return None;
    };
    let placement = WindowPlacement {
        x: x.parse().ok()?,
        y: y.parse().ok()?,
        width: width.parse().ok()?,
        height: height.parse().ok()?,
        maximized: maximized.parse().ok()?,
    };
    let WindowPlacement { x, y, width, height, .. } = placement;
    let opens =
        width > 0 && height > 0 && x.checked_add(width).and(y.checked_add(height)).is_some();
    opens.then_some(placement)
}
