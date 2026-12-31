//! The app: one window for each chosen input, and a tray icon that lists the inputs.

use std::collections::HashSet;

use windows_reactor::*;

use crate::devices::{self, Device};
use crate::viewer::{self, Viewer};
use crate::{checked, icon, settings};

/// The key of the window that shows when no input is open.
const EMPTY: &str = "empty";
const QUIT: &str = "quit";

pub enum Message {
    Started,
    /// A device connected or disconnected.
    DevicesChanged,
    /// The user picked the tray menu item with this key. An input's key is its device's ID.
    Picked(Key),
    /// The window of the device with this ID closed.
    Closed(String),
    TrayClicked,
}

pub struct Inputs {
    devices: Vec<Device>,
    /// The IDs of the inputs to show, saved across launches.
    /// Until the user chooses, every connected device shows.
    chosen: Option<Vec<String>>,
    /// The IDs of the inputs that have a window.
    open: HashSet<String>,
}

impl Inputs {
    fn chosen(&self) -> Vec<String> {
        let all = || self.devices.iter().map(|device| device.id.clone()).collect();
        self.chosen.clone().unwrap_or_else(all)
    }

    /// The chosen inputs that are connected.
    fn wanted(&self) -> Vec<&Device> {
        let chosen = self.chosen();
        self.devices.iter().filter(|device| chosen.contains(&device.id)).collect()
    }

    /// Chooses an input, or takes it out of the chosen ones.
    fn toggle(&mut self, id: &str) {
        let mut chosen = self.chosen();
        match chosen.iter().position(|other| other == id) {
            Some(index) => _ = chosen.remove(index),
            None => chosen.push(id.to_owned()),
        }
        // A device ID never holds a line break, so the IDs are saved one to a line.
        settings::set("inputs", chosen.join("\n"));
        self.chosen = Some(chosen);
    }

    /// Opens a window for each wanted input that has none.
    /// The view leaves out the other inputs, which closes their windows.
    fn sync(&mut self, context: &ApplicationContext<Self>) {
        let wanted: Vec<String> = self.wanted().iter().map(|device| device.id.clone()).collect();
        self.open.retain(|id| wanted.contains(id));
        for id in wanted {
            if self.open.insert(id.clone()) {
                context.show_window(id);
            }
        }
    }

    fn tray_menu(&self) -> Vec<MenuItem> {
        let chosen = self.chosen();
        let input = |device: &Device| {
            MenuItem::item(device.id.as_str(), checked(chosen.contains(&device.id), &device.name))
        };
        let mut menu: Vec<MenuItem> = self.devices.iter().map(input).collect();
        if menu.is_empty() {
            menu.push(MenuItem::disabled("none", checked(false, "No Inputs Connected")));
        }
        menu.extend([
            MenuItem::separator("separator"),
            MenuItem::item(QUIT, checked(false, "Quit cdisplay")),
        ]);
        menu
    }
}

impl Application for Inputs {
    type Input = ();
    type Message = Message;

    fn create(_: &(), context: &ApplicationContext<Self>) -> Self {
        let sender = context.sender();
        _ = devices::watch(move || _ = sender.send(Message::DevicesChanged));
        // Windows open after the first view, so the app tells itself to start.
        _ = context.sender().send(Message::Started);
        Self {
            devices: devices::video(),
            chosen: settings::get("inputs").map(|ids| ids.lines().map(str::to_owned).collect()),
            open: HashSet::new(),
        }
    }

    fn update(&mut self, message: Message, context: &ApplicationContext<Self>) {
        match &message {
            Message::Started => {}
            Message::DevicesChanged => self.devices = devices::video(),
            Message::Picked(key) => match key.as_str() {
                Some(QUIT) => return context.exit(),
                Some(id) => self.toggle(id),
                None => {}
            },
            // Closing a window by hand deselects its input.
            // A window that closed because its device went away is no longer in `open`.
            Message::Closed(id) => {
                if self.open.contains(id) {
                    self.toggle(id);
                }
            }
            Message::TrayClicked => {
                self.open.iter().for_each(|id| context.show_window(id.as_str()))
            }
        }
        self.sync(context);

        // With no window, nothing but the tray icon shows that the app is running.
        let asked_for_windows = matches!(message, Message::Started | Message::TrayClicked);
        if asked_for_windows && self.open.is_empty() {
            context.show_window(EMPTY);
        }
    }

    fn view(&self, _: &(), context: &ApplicationViewContext<Self>) -> ApplicationView {
        let mut view = ApplicationView::new();
        let wanted = self.wanted();
        if wanted.is_empty() {
            view = view.window::<Empty>(EMPTY, ());
        }
        for device in wanted {
            let input = viewer::Input {
                device: device.clone(),
                on_close: context.callback(Message::Closed),
            };
            view = view.window::<Viewer>(device.id.as_str(), input);
        }
        let tray = NotifyIcon::new(icon())
            .tooltip("cdisplay")
            .on_activate(context.callback(|_| Message::TrayClicked))
            .menu(Menu::new(self.tray_menu(), context.callback(Message::Picked)));
        view.notify_icon("tray", tray)
    }
}

/// Says where the inputs are.
struct Empty;

impl Component for Empty {
    type Input = ();
    type Message = ();

    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
        Self
    }

    fn view(&self, _: &(), context: &mut ViewContext<Self>) -> View {
        let visuals =
            WindowVisuals::new().client_size(440.0, 180.0).icon(icon()).maximizable(false);
        context.window_visuals(visuals);
        let text = "No input is open. Connect a capture card, or choose an input from the \
                    cdisplay icon in the notification area.";
        let text = TextBlock::new().text(text).text_wrapping(TextWrapping::Wrap).margin(24.0);
        context.window_frame("cdisplay", text)
    }
}
