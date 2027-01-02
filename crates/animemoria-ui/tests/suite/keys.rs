use std::str::FromStr;

use animemoria_core::Settings;
use animemoria_ui::{Chord, chord};
use anti_webui::prelude::{Key, Modifiers, NamedKey};
use global_hotkey::hotkey::{Code, HotKey, Modifiers as Held};

fn held(ctrl: bool, alt: bool, shift: bool, logo: bool) -> Modifiers {
    Modifiers {
        shift,
        ctrl,
        alt,
        logo,
    }
}

fn typed(character: &str) -> Key {
    Key::Character(character.to_owned())
}

fn registered(key: Key, modifiers: Modifiers) -> HotKey {
    let Chord::Keys(keys) = chord(&key, modifiers) else {
        panic!("{key:?} is not recorded");
    };
    HotKey::from_str(&keys).unwrap_or_else(|error| panic!("{keys}: {error}"))
}

#[test]
fn recorded_keys_are_accepted_by_the_registration() {
    let shift_logo = held(false, false, true, true);
    assert_eq!(
        registered(typed("s"), shift_logo),
        HotKey::new(Some(Held::SHIFT | Held::META), Code::KeyS)
    );
    assert_eq!(
        registered(typed("7"), held(true, true, false, false)),
        HotKey::new(Some(Held::CONTROL | Held::ALT), Code::Digit7)
    );
    for symbol in "`\\[]=-,.'/;".chars() {
        registered(typed(&symbol.to_string()), shift_logo);
    }
    for named in [
        NamedKey::Enter,
        NamedKey::Tab,
        NamedKey::Space,
        NamedKey::Backspace,
        NamedKey::Delete,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::Insert,
    ] {
        registered(Key::Named(named), shift_logo);
    }
    for number in 1..=24 {
        registered(Key::Named(NamedKey::F(number)), Modifiers::default());
    }
}

#[test]
fn the_default_shortcuts_follow_the_platform() {
    let primary = if cfg!(target_os = "macos") {
        Held::META
    } else {
        Held::CONTROL
    };
    let registered: Vec<HotKey> = Settings::default()
        .shortcuts
        .values()
        .map(|keys| HotKey::from_str(keys).unwrap())
        .collect();
    assert_eq!(
        registered,
        [
            HotKey::new(Some(primary | Held::SHIFT), Code::KeyS),
            HotKey::new(Some(primary | Held::SHIFT), Code::KeyR),
        ]
    );
}

#[test]
fn keys_that_cannot_be_a_shortcut_are_refused() {
    let none = Modifiers::default();
    let shift = held(false, false, true, false);
    let control = held(true, false, false, false);
    for (key, modifiers) in [
        (typed("a"), none),
        (typed("A"), shift),
        (typed("!"), control),
        (typed("ab"), control),
        (typed(""), control),
        (Key::Unidentified, control),
        (Key::Named(NamedKey::F(0)), control),
        (Key::Named(NamedKey::F(25)), control),
        (Key::Named(NamedKey::Enter), none),
    ] {
        assert_eq!(chord(&key, modifiers), Chord::Unusable, "{key:?}");
    }
}

#[test]
fn modifiers_alone_wait_and_escape_cancels() {
    let control = held(true, false, false, false);
    for named in [
        NamedKey::Shift,
        NamedKey::Control,
        NamedKey::Alt,
        NamedKey::Super,
        NamedKey::CapsLock,
    ] {
        assert_eq!(chord(&Key::Named(named), control), Chord::Waiting);
    }
    assert_eq!(
        chord(&Key::Named(NamedKey::Escape), control),
        Chord::Cancelled
    );
}
