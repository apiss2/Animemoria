use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    Show(String),
    Busy(String),
    Hide,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Card<'a> {
    pub text: &'a str,
    pub spun: Option<Duration>,
}

#[derive(Default)]
pub struct Overlay {
    busy: Option<(String, Instant)>,
    flash: Option<(String, Instant)>,
}

impl Overlay {
    pub fn cue(&mut self, cue: Cue, now: Instant) {
        const SHOWN: Duration = Duration::from_millis(1500);
        match cue {
            Cue::Show(text) => self.flash = Some((text, now + SHOWN)),
            Cue::Busy(text) => {
                let since = self.busy.as_ref().map_or(now, |(_, since)| *since);
                self.busy = Some((text, since));
                self.flash = None;
            }
            Cue::Hide => *self = Self::default(),
        }
    }

    pub fn card(&self, now: Instant) -> Option<Card<'_>> {
        if let Some((text, _)) = self.flash.as_ref().filter(|(_, until)| now < *until) {
            return Some(Card { text, spun: None });
        }
        self.busy.as_ref().map(|(text, since)| Card {
            text,
            spun: Some(now.saturating_duration_since(*since)),
        })
    }
}
