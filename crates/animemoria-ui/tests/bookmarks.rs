use animemoria_ipc::BookmarkSummary;
use animemoria_ui::{bookmark_label, web_page};

fn bookmark(position: Option<f64>, url: Option<&str>) -> BookmarkSummary {
    BookmarkSummary {
        id: 1,
        title: "作品".into(),
        episode: Some("第2話".into()),
        position_seconds: position,
        url: url.map(str::to_owned),
        memo: String::new(),
        created_unix_ms: 0,
    }
}

#[test]
fn labels_show_the_work_episode_and_time() {
    let cases = [
        (Some(0.0), "作品  第2話  0:00"),
        (Some(754.9), "作品  第2話  12:34"),
        (Some(3723.0), "作品  第2話  1:02:03"),
        (Some(-1.0), "作品  第2話"),
        (Some(f64::NAN), "作品  第2話"),
        (None, "作品  第2話"),
    ];
    for (position, expected) in cases {
        assert_eq!(bookmark_label(&bookmark(position, None)), expected);
    }
}

#[test]
fn only_web_pages_are_opened() {
    let cases = [
        (Some("https://example.invalid/a?b=1&c=2"), true),
        (Some("http://localhost/watch"), true),
        (Some("file:///C:/Windows/System32/calc.exe"), false),
        (Some("C:\\tool.exe"), false),
        (Some("javascript:alert(1)"), false),
        (None, false),
    ];
    for (url, opened) in cases {
        assert_eq!(web_page(&bookmark(None, url)).is_some(), opened, "{url:?}");
    }
}
