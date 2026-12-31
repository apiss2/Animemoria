use std::sync::LazyLock;

use regex::Regex;

static MARKER: LazyLock<Regex> = LazyLock::new(|| {
    const NUMBERED: &str =
        r"第\s*([0-9]+(?:\.[0-9]+)?|[〇零一二三四五六七八九十百]+)\s*(?:話|回|夜|羽)";
    const SPECIAL: &str = r"(?:特別[編篇]|番外[編篇]|総集[編篇]|OVA|OAD|\bSP\b)\s*[0-9]*";
    let pattern = format!(
        r"(?:通算\s*)?{NUMBERED}|#\s*([0-9]+)|(?i:\b(?:episode|ep\.?)\s*([0-9]+))|\b([0-9]+)\s*話|{SPECIAL}"
    );
    Regex::new(&pattern).expect("the episode pattern is valid")
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Episode {
    Number(u32),
    Special(String),
}

impl Episode {
    pub fn parse(text: &str) -> Option<Self> {
        let text = normalize(text);
        if let Some(found) = MARKER.captures(&text) {
            return Some(Self::from_marker(&found));
        }
        if text.is_empty() {
            return None;
        }
        Some(
            text.parse()
                .map_or_else(|_| Self::Special(text.clone()), Self::Number),
        )
    }

    pub fn label(&self) -> String {
        match self {
            Self::Number(number) => format!("第{number}話"),
            Self::Special(name) => name.clone(),
        }
    }

    fn from_marker(found: &regex::Captures) -> Self {
        let digits = (1..=4).find_map(|index| found.get(index));
        let Some(digits) = digits else {
            return Self::Special(found[0].trim().to_owned());
        };
        number(digits.as_str()).map_or_else(
            || Self::Special(format!("第{}話", digits.as_str())),
            Self::Number,
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub title: String,
    pub episode: Option<Episode>,
    pub confidence: f64,
}

impl Work {
    pub fn from_extension(
        title: Option<&str>,
        episode: Option<&str>,
        reported: Option<f64>,
    ) -> Option<Self> {
        const EXTENSION_CONFIDENCE: f64 = 0.95;
        const EXTENSION_PARTIAL: f64 = 0.8;
        let title = clean(title?)?;
        let episode = episode.and_then(Episode::parse);
        let limit = if episode.is_some() {
            EXTENSION_CONFIDENCE
        } else {
            EXTENSION_PARTIAL
        };
        let reported = reported.filter(|value| value.is_finite());
        Some(Self {
            title,
            episode,
            confidence: reported.map_or(limit, |value| value.clamp(0.0, limit)),
        })
    }

    pub fn from_media(title: &str, artist: &str) -> Option<Self> {
        const MEDIA_CONFIDENCE: f64 = 0.8;
        const MEDIA_PARTIAL: f64 = 0.6;
        let text = normalize(title);
        let split = split(&text);
        let (title, episode) = match split {
            Some((before, episode)) => (clean(before).or_else(|| clean(artist)), Some(episode)),
            None => (clean(&text), None),
        };
        let confidence = if episode.is_some() {
            MEDIA_CONFIDENCE
        } else {
            MEDIA_PARTIAL
        };
        Some(Self {
            title: title?,
            episode,
            confidence,
        })
    }

    pub fn from_window(title: &str) -> Option<Self> {
        const WINDOW_CONFIDENCE: f64 = 0.4;
        let text = normalize(title);
        let (before, episode) = split(&text)?;
        Some(Self {
            title: clean(before)?,
            episode: Some(episode),
            confidence: WINDOW_CONFIDENCE,
        })
    }
}

pub fn folder_name(name: &str) -> Option<String> {
    const TITLE_BYTES: usize = 120;
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let replaced: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut end = replaced.len().min(TITLE_BYTES);
    while !replaced.is_char_boundary(end) {
        end -= 1;
    }
    let kept = replaced[..end].trim().trim_end_matches(['.', ' ']);
    if kept.is_empty() {
        return None;
    }
    let stem = kept.split('.').next().unwrap_or(kept).trim_end();
    let reserved = RESERVED.iter().any(|name| stem.eq_ignore_ascii_case(name));
    Some(if reserved {
        format!("_{kept}")
    } else {
        kept.to_owned()
    })
}

fn split(text: &str) -> Option<(&str, Episode)> {
    let found = MARKER.captures(text)?;
    let marker = found.get(0)?;
    Some((&text[..marker.start()], Episode::from_marker(&found)))
}

fn clean(title: &str) -> Option<String> {
    const SEPARATORS: &[char] = &[' ', '-', '|', ':', '/', '~', '–', '—', '・'];
    const OPENERS: &[char] = &['「', '『', '(', '【', '[', '<', '〈', '《'];
    const SITES: [&str; 4] = [
        "dアニメストア ニコニコ支店",
        "dアニメストア",
        "Google Chrome",
        "Microsoft Edge",
    ];
    let mut text = normalize(title);
    loop {
        let trimmed = text
            .trim_start_matches(SEPARATORS)
            .trim_end_matches(SEPARATORS)
            .trim_end_matches(OPENERS);
        let trimmed = unwrap(trimmed);
        let without_site = SITES
            .iter()
            .find_map(|site| trimmed.strip_suffix(site))
            .filter(|rest| rest.is_empty() || rest.ends_with(SEPARATORS))
            .unwrap_or(trimmed);
        if without_site.len() == text.len() {
            break;
        }
        text = without_site.to_owned();
    }
    (!text.is_empty()).then_some(text)
}

fn unwrap(text: &str) -> &str {
    const WRAPPERS: [(char, char); 2] = [('『', '』'), ('「', '」')];
    WRAPPERS
        .iter()
        .find_map(|&(open, close)| text.strip_prefix(open)?.strip_suffix(close))
        .unwrap_or(text)
}

fn normalize(text: &str) -> String {
    let narrow: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200b}' | '\u{feff}'))
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        })
        .collect();
    narrow.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn number(text: &str) -> Option<u32> {
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        return text.parse().ok();
    }
    let mut total = 0_u32;
    let mut digit = 0_u32;
    for c in text.chars() {
        let unit = match c {
            '十' => 10,
            '百' => 100,
            _ => {
                digit = digit.checked_mul(10)?.checked_add(
                    "〇一二三四五六七八九"
                        .chars()
                        .position(|d| d == c)
                        .map_or(0, |d| d as u32),
                )?;
                continue;
            }
        };
        total = total.checked_add(digit.max(1).checked_mul(unit)?)?;
        digit = 0;
    }
    total.checked_add(digit)
}
