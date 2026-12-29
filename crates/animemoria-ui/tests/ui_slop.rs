use std::path::Path;
use std::str::FromStr;

use animemoria_ui::Form;
use proc_macro2::{Delimiter, TokenStream, TokenTree};

const LONGEST_LABEL: usize = 14;
const UNITS: [&str; 5] = ["秒", "px", "MB", "Mbps", "%"];
const BANNED: [&str; 9] = [
    "はじめに",
    "してください",
    "できます",
    "可能です",
    "注意",
    "※",
    "ドロップ",
    "状態を更新",
    "一覧を更新",
];
const PAIRS: [(char, char); 2] = [('（', '）'), ('(', ')')];
const HUB_CALLS: [&str; 3] = ["tabs", "tab", "card"];
const NOT_SETTINGS: [&str; 8] = [
    "editor",
    "pan",
    "canvas",
    "onboarding",
    "Document",
    "Workspace",
    "Still",
    "Video",
];

#[derive(Default)]
struct Source {
    strings: Vec<String>,
    identifiers: Vec<String>,
    calls: Vec<String>,
}

impl Source {
    fn read(code: &str) -> Self {
        let mut source = Self::default();
        source.walk(TokenStream::from_str(code).unwrap());
        source
    }

    fn walk(&mut self, tokens: TokenStream) {
        let mut previous = None;
        for token in tokens {
            match &token {
                TokenTree::Group(group) => {
                    if group.delimiter() == Delimiter::Parenthesis
                        && let Some(name) = previous.take()
                    {
                        self.calls.push(name);
                    }
                    self.walk(group.stream());
                }
                TokenTree::Literal(literal) => {
                    if let Ok(text) = syn::parse_str::<syn::LitStr>(&literal.to_string()) {
                        self.strings.push(text.value());
                    }
                }
                TokenTree::Ident(name) => self.identifiers.push(name.to_string()),
                TokenTree::Punct(_) => {}
            }
            previous = match token {
                TokenTree::Ident(name) => Some(name.to_string()),
                _ => None,
            };
        }
    }
}

fn without_placeholders(text: &str) -> String {
    let mut depth = 0_usize;
    text.chars()
        .filter(|character| {
            match character {
                '{' => depth += 1,
                '}' => {
                    depth = depth.saturating_sub(1);
                    return false;
                }
                _ => {}
            }
            depth == 0
        })
        .collect()
}

fn supplements(text: &str) -> bool {
    PAIRS.iter().any(|&(open, close)| {
        let mut pieces = text.split(open);
        let before = pieces.next().unwrap_or_default();
        before.contains(close)
            || pieces.any(|piece| {
                piece
                    .split_once(close)
                    .is_none_or(|(inside, after)| !UNITS.contains(&inside) || after.contains(close))
            })
    })
}

fn wording(text: &str) -> Vec<&'static str> {
    let shown = without_placeholders(text);
    let mut found: Vec<&'static str> = BANNED
        .into_iter()
        .filter(|word| shown.contains(word))
        .collect();
    if shown.contains('。') {
        found.push("。");
    }
    if supplements(&shown) {
        found.push("括弧補足");
    }
    if shown.chars().count() > LONGEST_LABEL {
        found.push("長すぎる文言");
    }
    found
}

fn violations(file: &str, code: &str) -> Vec<String> {
    let source = Source::read(code);
    let words = source.strings.iter().flat_map(|text| {
        wording(text)
            .into_iter()
            .map(move |found| format!("{file}: {found}: {text}"))
    });
    let hubs = source
        .calls
        .iter()
        .filter(|name| HUB_CALLS.contains(&name.as_str()))
        .map(|name| format!("{file}: {name}()"));
    let strangers = source
        .identifiers
        .iter()
        .filter(|name| file == "settings.rs" && NOT_SETTINGS.contains(&name.as_str()))
        .map(|name| format!("{file}: 設定画面に {name}"));
    words.chain(hubs).chain(strangers).collect()
}

#[test]
fn the_screens_carry_no_slop() {
    let views = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/view");
    let mut checked = Vec::new();
    let mut found = Vec::new();
    for entry in std::fs::read_dir(views).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            let code = std::fs::read_to_string(&path).unwrap();
            found.extend(violations(&file, &code));
            checked.push(file);
        }
    }
    assert!(checked.contains(&"settings.rs".to_owned()), "{checked:?}");
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn the_labels_given_to_the_screens_carry_no_slop() {
    let labels = Form::SHORTCUTS
        .iter()
        .map(|(_, label)| *label)
        .chain(Form::ASPECTS.iter().map(|(_, label)| *label));
    for label in labels {
        assert_eq!(wording(label), Vec::<&str>::new(), "{label}");
    }
}

#[test]
fn slop_wording_is_caught() {
    for (text, expected) in [
        ("撮ったものを開く。", "。"),
        ("保存先（相対はピクチャ内）", "括弧補足"),
        ("GIF (最長15秒)", "括弧補足"),
        ("閉じ忘れ（秒", "括弧補足"),
        ("秒）", "括弧補足"),
        ("はじめに", "はじめに"),
        ("入力してください", "してください"),
        ("ドロップもできます", "できます"),
        ("変更が可能です", "可能です"),
        ("注意", "注意"),
        ("※必須", "※"),
        ("状態を更新", "状態を更新"),
        ("一覧を更新", "一覧を更新"),
        ("あいうえおかきくけこさしすせそ", "長すぎる文言"),
    ] {
        assert!(wording(text).contains(&expected), "{text}");
    }
}

#[test]
fn short_labels_pass() {
    for text in [
        "適用",
        "長さ（秒）",
        "幅 (px)",
        "{}×{}",
        "保存しました: {}",
        "{:.2} 〜 {:.2} 秒",
        "あいうえおかきくけこさしすせ",
    ] {
        assert_eq!(wording(text), Vec::<&str>::new(), "{text}");
    }
}

#[test]
fn slop_in_code_is_caught() {
    for (file, code) in [
        ("editor.rs", r#"fn f() { button("一覧を更新"); }"#),
        ("editor.rs", r#"fn f() { text(format!("{n}件（合計）")); }"#),
        ("editor.rs", r##"fn f() { text(r#"注意"#); }"##),
        ("mod.rs", "fn f() { tabs(selected, vec![]); }"),
        ("mod.rs", r#"fn f() { vec![tab("A", view)]; }"#),
        ("editor.rs", "fn f() { div().child(card()); }"),
        (
            "settings.rs",
            "fn f() { super::editor::file(client, path); }",
        ),
        ("settings.rs", "fn f() { onboarding::onboarding(client); }"),
    ] {
        assert!(!violations(file, code).is_empty(), "{code}");
    }
}

#[test]
fn ordinary_code_passes() {
    let code = r#"fn f() { page().child(button("適用")).child(text(format!("{}秒", n))); }"#;
    assert_eq!(violations("settings.rs", code), Vec::<String>::new());
}
