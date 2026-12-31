use animemoria_core::{Episode, Work, folder_name};

fn number(value: u32) -> Option<Episode> {
    Some(Episode::Number(value))
}

fn special(name: &str) -> Option<Episode> {
    Some(Episode::Special(name.to_owned()))
}

#[test]
fn episode_labels_are_normalized() {
    let cases = [
        ("第1話", number(1)),
        ("第１話", number(1)),
        ("#01", number(1)),
        ("＃12", number(12)),
        ("1話", number(1)),
        ("03", number(3)),
        ("EPISODE 4", number(4)),
        ("ep.5", number(5)),
        ("第0話", number(0)),
        ("第十二話", number(12)),
        ("第二十話", number(20)),
        ("第百三話", number(103)),
        ("通算第25話", number(25)),
        ("第13話(第2期1話)", number(13)),
        ("第二夜", number(2)),
        ("第12.5話", special("第12.5話")),
        ("特別編", special("特別編")),
        ("番外篇2", special("番外篇2")),
        ("OVA 1", special("OVA 1")),
        ("エピローグ", special("エピローグ")),
        ("", None),
        ("  ", None),
    ];
    for (text, expected) in cases {
        assert_eq!(Episode::parse(text), expected, "{text:?}");
    }
}

#[test]
fn a_label_reads_back_as_the_same_episode() {
    for episode in [Episode::Number(7), Episode::Special("総集編".into())] {
        assert_eq!(Episode::parse(&episode.label()), Some(episode));
    }
}

#[test]
fn a_report_of_the_browser_is_trusted_as_far_as_it_is_complete() {
    let full = Work::from_extension(Some(" 作品　Ａ "), Some("#2"), None).unwrap();
    assert_eq!((full.title.as_str(), full.episode), ("作品 A", number(2)));
    assert_eq!(full.confidence, 0.95);
    let partial = Work::from_extension(Some("作品A"), None, Some(1.0)).unwrap();
    assert_eq!(partial.confidence, 0.8);
    let doubtful = Work::from_extension(Some("作品A"), Some("第1話"), Some(0.5)).unwrap();
    assert_eq!(doubtful.confidence, 0.5);
    let broken = Work::from_extension(Some("作品A"), Some("第1話"), Some(f64::NAN)).unwrap();
    assert_eq!(broken.confidence, 0.95);
    assert_eq!(Work::from_extension(None, Some("第1話"), None), None);
    assert_eq!(Work::from_extension(Some(" | "), None, None), None);
}

#[test]
fn media_information_is_read_with_the_artist_as_a_fallback_title() {
    let combined = Work::from_media("作品B 第3話 はじまり", "").unwrap();
    assert_eq!(
        (combined.title.as_str(), combined.episode),
        ("作品B", number(3))
    );
    assert_eq!(combined.confidence, 0.8);
    let split = Work::from_media("第4話 つづき", "作品C").unwrap();
    assert_eq!((split.title.as_str(), split.episode), ("作品C", number(4)));
    let plain = Work::from_media("映画D", "").unwrap();
    assert_eq!((plain.episode, plain.confidence), (None, 0.6));
    assert_eq!(Work::from_media("第4話", ""), None);
    assert_eq!(Work::from_media("", "作品C"), None);
}

#[test]
fn a_window_title_identifies_a_work_only_with_an_episode() {
    let cases = [
        ("作品E 第5話 | dアニメストア - Google Chrome", Some("作品E")),
        (
            "『作品F』#06 - dアニメストア - Microsoft\u{200b} Edge",
            Some("作品F"),
        ),
        ("[1080p] 作品G - 第07話.mkv - MPC-HC", Some("[1080p] 作品G")),
        ("受信トレイ - Google Chrome", None),
        ("第8話 - メモ帳", None),
    ];
    for (title, expected) in cases {
        let found = Work::from_window(title);
        assert_eq!(
            found.as_ref().map(|w| w.title.as_str()),
            expected,
            "{title}"
        );
        assert!(found.is_none_or(|w| w.confidence == 0.4));
    }
}

#[test]
fn folder_names_are_safe_to_create() {
    let cases = [
        ("Re:ゼロ/第2期?", Some("Re_ゼロ_第2期_")),
        ("作品. . ", Some("作品")),
        ("CON", Some("_CON")),
        ("nul.txt", Some("_nul.txt")),
        ("..", None),
        ("   ", None),
        ("a\tb", Some("a b")),
    ];
    for (name, expected) in cases {
        assert_eq!(folder_name(name).as_deref(), expected, "{name:?}");
    }
    let long = folder_name(&"あ".repeat(100)).unwrap();
    assert_eq!(long, "あ".repeat(40));
}
