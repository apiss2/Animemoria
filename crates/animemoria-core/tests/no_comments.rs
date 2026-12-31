use std::path::{Path, PathBuf};

struct Scanner {
    text: Vec<char>,
    at: usize,
    line: usize,
    comments: Vec<usize>,
}

impl Scanner {
    fn new(source: &str) -> Self {
        Self {
            text: source.chars().collect(),
            at: 0,
            line: 1,
            comments: Vec::new(),
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.text.get(self.at + ahead).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let next = self.peek(0)?;
        self.at += 1;
        self.line += usize::from(next == '\n');
        Some(next)
    }

    fn starts_comment(&self) -> bool {
        self.peek(0) == Some('/') && matches!(self.peek(1), Some('/' | '*'))
    }

    fn comment(&mut self) {
        self.comments.push(self.line);
        self.bump();
        if self.bump() == Some('/') {
            while self.bump().is_some_and(|c| c != '\n') {}
            return;
        }
        while let Some(c) = self.bump() {
            if c == '*' && self.peek(0) == Some('/') {
                self.bump();
                return;
            }
        }
    }

    fn quoted(&mut self) {
        let quote = self.bump();
        while let Some(c) = self.bump() {
            if c == '\\' {
                self.bump();
            } else if Some(c) == quote {
                return;
            }
        }
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek(0).filter(|c| is_word(*c)) {
            word.push(c);
            self.bump();
        }
        word
    }

    fn rust(mut self) -> Vec<usize> {
        while let Some(next) = self.peek(0) {
            match next {
                _ if self.starts_comment() => self.comment(),
                '"' => self.quoted(),
                '\'' => self.character_or_lifetime(),
                c if is_word(c) => self.rust_word(),
                _ => {
                    self.bump();
                }
            }
        }
        self.comments
    }

    fn character_or_lifetime(&mut self) {
        if self.peek(1) == Some('\\') || self.peek(2) == Some('\'') {
            self.quoted();
        } else {
            self.bump();
        }
    }

    fn rust_word(&mut self) {
        if matches!(self.word().as_str(), "r" | "br" | "cr") {
            self.raw_string();
        }
    }

    fn raw_string(&mut self) {
        let hashes = (0..).take_while(|i| self.peek(*i) == Some('#')).count();
        if self.peek(hashes) != Some('"') {
            return;
        }
        self.at += hashes + 1;
        while let Some(c) = self.bump() {
            if c == '"' && (0..hashes).all(|i| self.peek(i) == Some('#')) {
                self.at += hashes;
                return;
            }
        }
    }

    fn javascript(mut self) -> Vec<usize> {
        self.script(false);
        self.comments
    }

    fn script(&mut self, inside_template: bool) {
        let mut value_may_start = true;
        let mut open = 0usize;
        while let Some(next) = self.peek(0) {
            if inside_template && next == '}' && open == 0 {
                return;
            }
            match next {
                _ if self.starts_comment() => self.comment(),
                c if c.is_whitespace() => {
                    self.bump();
                }
                _ => value_may_start = self.token(next, value_may_start, &mut open),
            }
        }
    }

    fn token(&mut self, next: char, value_may_start: bool, open: &mut usize) -> bool {
        match next {
            '"' | '\'' => self.quoted(),
            '`' => self.template(),
            '/' if value_may_start => self.pattern(),
            c if is_word(c) => return is_keyword_before_a_value(&self.word()),
            _ => return self.punctuation(open),
        }
        false
    }

    fn punctuation(&mut self, open: &mut usize) -> bool {
        let mark = self.bump();
        match mark {
            Some('{') => *open += 1,
            Some('}') => *open = open.saturating_sub(1),
            _ => {}
        }
        !matches!(mark, Some(')' | ']'))
    }

    fn template(&mut self) {
        self.bump();
        while let Some(c) = self.bump() {
            match c {
                '`' => return,
                '\\' => {
                    self.bump();
                }
                '$' if self.peek(0) == Some('{') => {
                    self.bump();
                    self.script(true);
                    self.bump();
                }
                _ => {}
            }
        }
    }

    fn pattern(&mut self) {
        self.bump();
        let mut class = false;
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    self.bump();
                }
                '[' => class = true,
                ']' => class = false,
                '/' if !class => return,
                '\n' => return,
                _ => {}
            }
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn is_keyword_before_a_value(word: &str) -> bool {
    [
        "return", "typeof", "case", "delete", "void", "throw", "new", "in", "of", "yield", "await",
    ]
    .contains(&word)
}

fn sources(directory: &Path, extension: &str, skipped: &[&str], found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let name = path.file_name().unwrap().to_string_lossy();
            if !skipped.contains(&name.as_ref()) {
                sources(&path, extension, skipped, found);
            }
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
}

fn production() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for package in std::fs::read_dir(root.join("crates")).unwrap() {
        let source = package.unwrap().path().join("src");
        sources(&source, "rs", &[], &mut found);
    }
    let skipped = ["test", "node_modules"];
    sources(&root.join("extension"), "js", &skipped, &mut found);
    for extension in ["js", "ts"] {
        sources(&root.join("server/src"), extension, &[], &mut found);
    }
    found
}

fn comments_in(path: &Path) -> Vec<usize> {
    let scanner = Scanner::new(&std::fs::read_to_string(path).unwrap());
    if path.extension().is_some_and(|e| e == "js" || e == "ts") {
        scanner.javascript()
    } else {
        scanner.rust()
    }
}

#[test]
fn production_code_has_no_comments() {
    let files = production();
    for extension in ["rs", "js"] {
        assert!(
            files.iter().any(|f| f.extension().unwrap() == extension),
            "no {extension} file was checked"
        );
    }
    let found: Vec<String> = files
        .iter()
        .flat_map(|file| {
            comments_in(file)
                .into_iter()
                .map(move |line| format!("{}:{line}", file.display()))
        })
        .collect();
    assert!(found.is_empty(), "comments:\n{}", found.join("\n"));
}

#[test]
fn every_kind_of_rust_comment_is_found() {
    for source in [
        "let a = 1; // note",
        "/// docs\nfn a() {}",
        "//! module docs",
        "fn a() { /* note */ }",
        "/** docs */\nstruct A;",
        "/* never closed",
        "let q = '\"'; // after a quote character",
        "let e = '\\''; // after an escaped quote",
        "fn a<'long>(x: &'long str) {} // after lifetimes",
        "let r = r#\"\"quoted\"\"#; // after a raw string",
        "let s = \"ends with a backslash \\\\\"; // after it",
    ] {
        assert!(!Scanner::new(source).rust().is_empty(), "{source}");
    }
    assert_eq!(Scanner::new("a\n\"b\nc\"\n// d").rust(), [4]);
}

#[test]
fn rust_literals_are_not_taken_for_comments() {
    for source in [
        "let url = \"https://example.com/*\";",
        "let raw = r#\"say \"//\" and /*\"#;",
        "let raw = r\"C:\\\"; let b = br##\"\"# //\"##;",
        "let bytes = b\"//\"; let slash = b'/'; let c = c\"//\";",
        "let escaped = \"\\\" // \";",
        "let ratio = a / b; let r#type = 1;",
        "let many = \"first\n// second\";",
    ] {
        assert_eq!(Scanner::new(source).rust(), [0; 0], "{source}");
    }
}

#[test]
fn every_kind_of_javascript_comment_is_found() {
    for source in [
        "const a = 1; // note",
        "/** docs */\nfunction a() {}",
        "const t = `${a /* inside */}`;",
        "const r = /\"/; // after a pattern",
        "const half = a / 2; // after a division",
        "const n = f(x) / 2; /* after a call */",
        "const t = `${`${b}`}`; // after nested templates",
    ] {
        assert!(!Scanner::new(source).javascript().is_empty(), "{source}");
    }
}

#[test]
fn javascript_literals_are_not_taken_for_comments() {
    for source in [
        "const url = \"https://example.com/*\"; const other = '//';",
        "const t = `https://${host}/* ${ { a: \"}\" }.a } //`;",
        "const p = /https?:\\/\\/[/*]+/; if (/\\/*$/.test(url)) {}",
        "return /[\"'`]\\//g;",
        "const escaped = 'it\\'s // fine';",
    ] {
        assert_eq!(Scanner::new(source).javascript(), [0; 0], "{source}");
    }
}
