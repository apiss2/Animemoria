use animemoria_core::Appearance;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAppearance, NSApplication};
use objc2_foundation::NSString;

pub fn sync_title_bar(appearance: Appearance) {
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
