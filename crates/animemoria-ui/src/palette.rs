use animemoria_core::Appearance;
use anti_webui::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub theme: Theme,
    pub bar_border: Color,
    pub canvas: Color,
    pub icon: Color,
    pub track: Color,
}

impl Palette {
    pub const fn light() -> Self {
        Self {
            theme: Theme {
                page: rgb(0xf3f4f6),
                surface: rgb(0xffffff),
                surface_muted: rgb(0xffffff),
                overlay: rgb(0xffffff),
                hover: rgba(0x0000000d),
                pressed: rgba(0x00000017),
                selected: rgba(0x00000012),
                text: rgb(0x1c2026),
                text_muted: rgb(0x5e6673),
                text_disabled: rgb(0x9aa1ac),
                on_accent: rgb(0xffffff),
                border: rgb(0xd2d7df),
                border_strong: rgb(0xb4bbc6),
                accent: rgb(0x3d68cc),
                accent_hover: rgb(0x355cb8),
                accent_pressed: rgb(0x2e50a3),
                accent_text: rgb(0x3d68cc),
                accent_muted: rgb(0xdfe7f8),
                success: rgb(0x3d68cc),
                focus_ring: rgba(0x3d68cc99),
                field_focus_ring: rgba(0x3d68cc40),
                tooltip: rgb(0x2b313a),
                on_tooltip: rgb(0xffffff),
                text_selection: rgba(0x3d68cc40),
                ..Theme::light()
            },
            bar_border: rgb(0xdfe3e8),
            canvas: rgb(0xe7eaef),
            icon: rgb(0x2b313a),
            track: rgb(0xc3c9d3),
        }
    }

    pub const fn dark() -> Self {
        Self {
            theme: Theme {
                page: rgb(0x20242b),
                surface: rgb(0x272c35),
                surface_muted: rgb(0x272c35),
                overlay: rgb(0x272c35),
                hover: rgba(0xffffff12),
                pressed: rgba(0xffffff1f),
                selected: rgba(0xffffff1a),
                text: rgb(0xe8ecf2),
                text_muted: rgb(0x9aa3b2),
                text_disabled: rgb(0x626a78),
                on_accent: rgb(0x10141c),
                border: rgb(0x353b46),
                border_strong: rgb(0x4a515e),
                accent: rgb(0x6b9df8),
                accent_hover: rgb(0x82adf9),
                accent_pressed: rgb(0x5a8de8),
                accent_text: rgb(0x6b9df8),
                accent_muted: rgb(0x24324d),
                success: rgb(0x6b9df8),
                focus_ring: rgba(0x6b9df899),
                field_focus_ring: rgba(0x6b9df840),
                tooltip: rgb(0x3a414d),
                on_tooltip: rgb(0xe8ecf2),
                text_selection: rgba(0x6b9df866),
                ..Theme::dark()
            },
            bar_border: rgb(0x2e343e),
            canvas: rgb(0x181b20),
            icon: rgb(0xe5e7eb),
            track: rgb(0x414854),
        }
    }

    pub const fn of(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Light => Self::light(),
            Appearance::Dark => Self::dark(),
        }
    }

    pub fn matching(theme: &Theme) -> Self {
        if *theme == Self::dark().theme {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn current() -> Self {
        Self::matching(&theme())
    }
}

pub fn apply_appearance(appearance: Appearance) {
    set_theme(Palette::of(appearance).theme);
    sync_title_bar(appearance);
}

#[cfg(windows)]
fn colorref(color: Color) -> winsafe::COLORREF {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8);
    winsafe::COLORREF::from_rgb(r, g, b)
}

#[cfg(windows)]
pub fn sync_title_bar(appearance: Appearance) {
    use winsafe::{DwmAttr, EnumThreadWindows, GetCurrentThreadId};

    let theme = Palette::of(appearance).theme;
    let _ = EnumThreadWindows(GetCurrentThreadId(), |window| {
        for attribute in [
            DwmAttr::UseImmersiveDarkMode(appearance == Appearance::Dark),
            DwmAttr::CaptionColor(colorref(theme.page)),
            DwmAttr::TextColor(colorref(theme.text)),
        ] {
            let _ = window.DwmSetWindowAttribute(attribute);
        }
        true
    });
}

#[cfg(target_os = "macos")]
pub fn sync_title_bar(appearance: Appearance) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAppearance, NSApplication};
    use objc2_foundation::NSString;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let name = NSString::from_str(match appearance {
        Appearance::Light => "NSAppearanceNameAqua",
        Appearance::Dark => "NSAppearanceNameDarkAqua",
    });
    let named = NSAppearance::appearanceNamed(&name);
    NSApplication::sharedApplication(main_thread).setAppearance(named.as_deref());
}
