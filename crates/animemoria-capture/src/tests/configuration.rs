use crate::macos::configuration;

#[test]
fn a_window_is_captured_at_its_own_size_without_the_windows_attached_to_it() {
    let chosen = configuration((2880, 1556));
    assert!(!chosen.includes_child_windows());
    assert_eq!((chosen.width(), chosen.height()), (2880, 1556));
}
