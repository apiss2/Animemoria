use std::cell::RefCell;
use std::collections::BTreeMap;
use std::error::Error;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

use animemoria_core::Action;
use animemoria_daemon::{Event, Input, TrayItem, TrayMenu, TrayPicture, shortcut_conflict};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use winsafe::co;
use winsafe::prelude::*;
use winsafe::{self as w, gui};

use super::osd::Osd;

pub enum UiCommand {
    Register(BTreeMap<Action, String>, Sender<Result<(), String>>),
    Menu(TrayMenu),
    Osd(String),
    Quit,
}

struct Shortcuts {
    manager: GlobalHotKeyManager,
    keys: Vec<(HotKey, Action)>,
}

impl Shortcuts {
    fn replace(&mut self, wanted: &BTreeMap<Action, String>) -> Result<(), String> {
        let parsed = parse(wanted)?;
        let previous = self.release();
        let failed = self.add(parsed);
        if failed.is_empty() {
            return Ok(());
        }
        self.restore(previous);
        Err(shortcut_conflict(wanted, &failed))
    }

    fn release(&mut self) -> Vec<(HotKey, Action)> {
        let released = std::mem::take(&mut self.keys);
        for (key, _) in &released {
            self.manager.unregister(*key).ok();
        }
        released
    }

    fn restore(&mut self, previous: Vec<(HotKey, Action)>) {
        if !previous.is_empty() {
            self.release();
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
            .filter_map(|event| {
                let found = self.keys.iter().find(|(key, _)| key.id() == event.id());
                found.map(|(_, action)| *action)
            })
            .collect()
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
}

impl Host {
    fn step(&mut self) {
        let pressed = Instant::now();
        for action in self.shortcuts.pressed() {
            self.send(Input::Shortcut(action, pressed));
        }
        for event in MenuEvent::receiver().try_iter() {
            if let Some(item) = TrayItem::parse(event.id().as_ref()) {
                self.send(Input::Tray(item));
            }
        }
        while let Ok(command) = self.commands.try_recv() {
            self.obey(command);
        }
        self.osd.expire();
    }

    fn send(&self, input: Input) {
        self.events.send(Event::Input(input)).ok();
    }

    fn obey(&mut self, command: UiCommand) {
        match command {
            UiCommand::Register(wanted, reply) => {
                reply.send(self.shortcuts.replace(&wanted)).ok();
            }
            UiCommand::Menu(menu) => self.show_menu(&menu),
            UiCommand::Osd(text) => self.osd.show(text),
            UiCommand::Quit => w::PostQuitMessage(0),
        }
    }

    fn show_menu(&mut self, menu: &TrayMenu) {
        if let Err(error) = self.items.show(menu) {
            tracing::warn!(%error, "the tray menu cannot be updated");
        }
        self.tray
            .set_tooltip(Some(format!("Animemoria - {}", menu.status)))
            .ok();
    }
}

fn icon() -> Result<Icon, Box<dyn Error>> {
    let picture = TrayPicture::decode(include_bytes!("../../../../assets/tray-windows.png"))?;
    Ok(Icon::from_rgba(
        picture.rgba,
        picture.width,
        picture.height,
    )?)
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

pub fn run(events: Sender<Event>, commands: Receiver<UiCommand>) -> Result<(), Box<dyn Error>> {
    let window = gui::WindowMain::new(gui::WindowMainOpts {
        class_name: "AnimemoriaResident",
        style: co::WS::POPUP,
        ex_style: co::WS_EX::LAYERED
            | co::WS_EX::TOPMOST
            | co::WS_EX::TOOLWINDOW
            | co::WS_EX::NOACTIVATE
            | co::WS_EX::TRANSPARENT,
        ..Default::default()
    });
    let items = Items {
        status: MenuItem::new("待機中", false, None),
        recent: Submenu::new(TrayItem::RECENT_HEADING, false),
    };
    let host = Rc::new(RefCell::new(Host {
        events,
        commands,
        shortcuts: Shortcuts {
            manager: GlobalHotKeyManager::new()?,
            keys: Vec::new(),
        },
        tray: tray(&items)?,
        items,
        osd: Osd::new(&window),
    }));
    attach(&window, &host);
    window
        .run_main(Some(co::SW::HIDE))
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn attach(window: &gui::WindowMain, host: &Rc<RefCell<Host>>) {
    const TIMER: usize = 1;
    const INTERVAL_MILLIS: u32 = 15;
    let created = window.clone();
    window.on().wm_create(move |_| {
        created.hwnd().SetTimer(TIMER, INTERVAL_MILLIS, None)?;
        Ok(0)
    });
    let ending = host.clone();
    window.on().wm_end_session(move |session| {
        if session.is_session_being_ended
            && let Ok(host) = ending.try_borrow()
        {
            host.send(Input::Tray(TrayItem::Quit));
        }
        Ok(())
    });
    let stepping = host.clone();
    window.on().wm_timer(TIMER, move || {
        if let Ok(mut host) = stepping.try_borrow_mut() {
            host.step();
        }
        Ok(())
    });
}
