use std::collections::BTreeMap;
use std::error::Error;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

use animemoria_core::Action;
use animemoria_daemon::{Event, Input, TrayItem, TrayMenu};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
use objc2_foundation::{MainThreadMarker, NSDate, NSString};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::banner::{Banner, Notice};
use super::osd::Osd;

pub enum UiCommand {
    Register(BTreeMap<Action, String>, Sender<Result<(), String>>),
    Show(View),
    Fail(Notice),
    Quit,
}

pub enum View {
    Menu(TrayMenu),
    Osd(String),
    Notice(Notice),
}

struct Shortcuts {
    manager: GlobalHotKeyManager,
    keys: Vec<(HotKey, Action)>,
}

impl Shortcuts {
    fn replace(&mut self, wanted: &BTreeMap<Action, String>) -> Result<(), String> {
        let parsed = parse(wanted)?;
        let previous = self.clear();
        let failed = self.add(parsed);
        if failed.is_empty() {
            return Ok(());
        }
        let refused: Vec<&str> = failed
            .iter()
            .filter_map(|action| wanted.get(action).map(String::as_str))
            .collect();
        self.restore(previous);
        Err(format!(
            "登録できないキーがあります: {}",
            refused.join(", ")
        ))
    }

    fn clear(&mut self) -> Vec<(HotKey, Action)> {
        let previous = std::mem::take(&mut self.keys);
        for (key, _) in &previous {
            self.manager.unregister(*key).ok();
        }
        previous
    }

    fn restore(&mut self, previous: Vec<(HotKey, Action)>) {
        if !previous.is_empty() {
            self.clear();
            self.add(previous);
        }
    }

    fn add(&mut self, keys: Vec<(HotKey, Action)>) -> Vec<Action> {
        let mut failed = Vec::new();
        for (key, action) in keys {
            match self.manager.register(key) {
                Ok(()) => self.keys.push((key, action)),
                Err(_) => failed.push(action),
            }
        }
        failed
    }

    fn pressed(&self) -> Vec<Action> {
        GlobalHotKeyEvent::receiver()
            .try_iter()
            .filter(|event| event.state() == HotKeyState::Pressed)
            .filter_map(|event| self.action(event.id()))
            .collect()
    }

    fn action(&self, id: u32) -> Option<Action> {
        let found = self.keys.iter().find(|(key, _)| key.id() == id);
        found.map(|(_, action)| *action)
    }
}

fn parse(wanted: &BTreeMap<Action, String>) -> Result<Vec<(HotKey, Action)>, String> {
    wanted
        .iter()
        .map(|(action, text)| {
            text.parse::<HotKey>()
                .map(|key| (key, *action))
                .map_err(|_| format!("ショートカットを解釈できません: {text}"))
        })
        .collect()
}

struct Host {
    events: Sender<Event>,
    commands: Receiver<UiCommand>,
    shortcuts: Shortcuts,
    items: Items,
    tray: TrayIcon,
    osd: Osd,
    banner: Banner,
    closing: bool,
}

impl Host {
    fn step(&mut self) -> bool {
        self.forward_input();
        self.osd.expire();
        self.banner.expire();
        self.obey_pending() && (!self.closing || self.banner.shown())
    }

    fn forward_input(&self) {
        let pressed = Instant::now();
        for action in self.shortcuts.pressed() {
            self.send(Input::Shortcut(action, pressed));
        }
        for event in MenuEvent::receiver().try_iter() {
            if let Some(item) = TrayItem::parse(event.id().as_ref()) {
                self.send(Input::Tray(item));
            }
        }
    }

    fn obey_pending(&mut self) -> bool {
        while let Ok(command) = self.commands.try_recv() {
            if !self.obey(command) {
                return false;
            }
        }
        true
    }

    fn send(&self, input: Input) {
        self.events.send(Event::Input(input)).ok();
    }

    fn obey(&mut self, command: UiCommand) -> bool {
        match command {
            UiCommand::Register(wanted, reply) => {
                reply.send(self.shortcuts.replace(&wanted)).ok();
            }
            UiCommand::Show(view) => self.present(view),
            UiCommand::Fail(notice) => {
                self.banner.show(notice);
                self.closing = true;
            }
            UiCommand::Quit => return false,
        }
        true
    }

    fn present(&mut self, view: View) {
        match view {
            View::Menu(menu) => self.describe(&menu),
            View::Osd(text) => self.osd.show(&text),
            View::Notice(notice) => self.banner.show(notice),
        }
    }

    fn describe(&self, menu: &TrayMenu) {
        if let Err(error) = self.items.show(menu) {
            tracing::warn!(%error, "the menu cannot be updated");
        }
        self.tray
            .set_tooltip(Some(format!("Animemoria - {}", menu.status)))
            .ok();
    }
}

struct Items {
    status: MenuItem,
    recent: Submenu,
}

impl Items {
    fn show(&self, menu: &TrayMenu) -> Result<(), tray_icon::menu::Error> {
        self.status.set_text(&menu.status);
        while self.recent.remove_at(0).is_some() {}
        for recent in &menu.recent {
            let id = TrayItem::Recent(recent.capture).id();
            let label = recent.label.replace('&', "&&");
            self.recent
                .append(&MenuItem::with_id(id, label, true, None))?;
        }
        self.recent.set_enabled(!menu.recent.is_empty());
        Ok(())
    }
}

fn icon() -> Result<Icon, Box<dyn Error>> {
    const ICON_SIZE: u32 = 32;
    let centre = f64::from(ICON_SIZE - 1) / 2.0;
    let pixels = (0..ICON_SIZE * ICON_SIZE)
        .flat_map(|index| {
            let x = f64::from(index % ICON_SIZE) - centre;
            let y = f64::from(index / ICON_SIZE) - centre;
            let inside = x.hypot(y) <= centre;
            [235, 90, 140, if inside { 255 } else { 0 }]
        })
        .collect();
    Ok(Icon::from_rgba(pixels, ICON_SIZE, ICON_SIZE)?)
}

fn menu(items: &Items) -> Result<Menu, tray_icon::menu::Error> {
    let menu = Menu::new();
    menu.append_items(&[
        &items.status,
        &PredefinedMenuItem::separator(),
        &items.recent,
    ])?;
    for (item, label) in TrayItem::COMMANDS {
        menu.append(&MenuItem::with_id(item.id(), label, true, None))?;
    }
    Ok(menu)
}

fn tray(items: &Items) -> Result<TrayIcon, Box<dyn Error>> {
    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu(items)?))
        .with_tooltip("Animemoria")
        .with_icon(icon()?)
        .build()?)
}

fn pump(application: &NSApplication, host: &mut Host) {
    const STEP_SECONDS: f64 = 0.015;
    const DEFAULT_MODE: &str = "kCFRunLoopDefaultMode";
    let mode = NSString::from_str(DEFAULT_MODE);
    let mut until = NSDate::dateWithTimeIntervalSinceNow(STEP_SECONDS);
    while let Some(event) = application.nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::Any,
        Some(&until),
        &mode,
        true,
    ) {
        if let Some(capture) = host.banner.click(&event) {
            host.send(Input::Open(capture));
        }
        application.sendEvent(&event);
        until = NSDate::distantPast();
    }
}

pub fn run(events: Sender<Event>, commands: Receiver<UiCommand>) -> Result<(), Box<dyn Error>> {
    let marker = MainThreadMarker::new().ok_or("resident UI must run on the main thread")?;
    let application = NSApplication::sharedApplication(marker);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    application.finishLaunching();
    let items = Items {
        status: MenuItem::new("待機中", false, None),
        recent: Submenu::new(TrayItem::RECENT_HEADING, false),
    };
    let mut host = Host {
        events,
        commands,
        shortcuts: Shortcuts {
            manager: GlobalHotKeyManager::new()?,
            keys: Vec::new(),
        },
        tray: tray(&items)?,
        items,
        osd: Osd::new(marker),
        banner: Banner::new(marker),
        closing: false,
    };
    while host.step() {
        pump(&application, &mut host);
    }
    Ok(())
}
