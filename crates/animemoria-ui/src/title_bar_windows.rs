use animemoria_core::Appearance;
use anti_webui::prelude::Color;
use winsafe::{COLORREF, DwmAttr, EnumThreadWindows, GetCurrentThreadId};

use crate::Palette;

fn colorref(color: Color) -> COLORREF {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8);
    COLORREF::from_rgb(r, g, b)
}

pub fn sync_title_bar(appearance: Appearance) {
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
