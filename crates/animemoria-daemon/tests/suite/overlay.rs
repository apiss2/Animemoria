use std::time::{Duration, Instant};

use animemoria_daemon::{Card, Cue, Overlay};

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

#[test]
fn a_message_disappears_by_itself_and_a_busy_one_stays_and_spins() {
    let start = Instant::now();
    let mut overlay = Overlay::default();
    assert_eq!(overlay.card(start), None);
    overlay.cue(Cue::Show("done".into()), start);
    let shown = Card {
        text: "done",
        spun: None,
    };
    assert_eq!(overlay.card(start + ms(1499)), Some(shown));
    assert_eq!(overlay.card(start + ms(1500)), None);
    overlay.cue(Cue::Busy("saving".into()), start);
    let spinning = overlay.card(start + ms(60_000)).unwrap();
    assert_eq!((spinning.text, spinning.spun), ("saving", Some(ms(60_000))));
    overlay.cue(Cue::Hide, start);
    assert_eq!(overlay.card(start), None);
}

#[test]
fn a_message_covers_the_busy_one_only_while_it_lasts_and_the_spin_goes_on() {
    let start = Instant::now();
    let mut overlay = Overlay::default();
    overlay.cue(Cue::Show("old".into()), start);
    overlay.cue(Cue::Busy("first".into()), start + ms(100));
    assert_eq!(overlay.card(start + ms(100)).unwrap().text, "first");
    overlay.cue(Cue::Show("note".into()), start + ms(200));
    assert_eq!(overlay.card(start + ms(300)).unwrap().text, "note");
    overlay.cue(Cue::Busy("second".into()), start + ms(400));
    let card = overlay.card(start + ms(500)).unwrap();
    assert_eq!((card.text, card.spun), ("second", Some(ms(400))));
}
