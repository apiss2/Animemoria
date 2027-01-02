use anti_webui::prelude::{Key, Modifiers, NamedKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chord {
    Waiting,
    Cancelled,
    Unusable,
    Keys(String),
}

const META: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Super"
};

pub fn chord(key: &Key, held: Modifiers) -> Chord {
    let standalone = matches!(key, Key::Named(NamedKey::F(1..=24)));
    let name = match key {
        Key::Named(NamedKey::Escape) => return Chord::Cancelled,
        Key::Named(
            NamedKey::Shift
            | NamedKey::Control
            | NamedKey::Alt
            | NamedKey::Super
            | NamedKey::CapsLock,
        ) => return Chord::Waiting,
        Key::Named(NamedKey::F(number @ 1..=24)) => format!("F{number}"),
        Key::Named(NamedKey::F(_)) | Key::Unidentified => return Chord::Unusable,
        Key::Named(named) => format!("{named:?}"),
        Key::Character(character) => {
            let mut characters = character.chars();
            match (characters.next(), characters.next()) {
                (Some(only), None)
                    if only.is_ascii_alphanumeric() || "`\\[]=-,.'/;".contains(only) =>
                {
                    only.to_ascii_uppercase().to_string()
                }
                _ => return Chord::Unusable,
            }
        }
    };
    if !(standalone || held.ctrl || held.alt || held.logo) {
        return Chord::Unusable;
    }
    let mut parts: Vec<&str> = [
        (held.ctrl, "Ctrl"),
        (held.alt, "Alt"),
        (held.logo, META),
        (held.shift, "Shift"),
    ]
    .into_iter()
    .filter_map(|(down, part)| down.then_some(part))
    .collect();
    parts.push(&name);
    Chord::Keys(parts.join("+"))
}
