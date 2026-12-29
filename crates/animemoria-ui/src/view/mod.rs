mod bookmarks;
mod canvas;
mod editor;
mod library;
mod onboarding;
mod pan;
mod settings;

use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_stitch::Area;
use animemoria_ui::{Client, Composite, Document, PanView, open};
use anti_webui::prelude::*;

const EDIT: usize = 0;
const PAN: usize = 1;
const SETTINGS: usize = 4;

#[derive(Clone)]
struct Workspace {
    client: Client,
    tab: Signal<usize>,
    document: Signal<Option<Document>>,
    tools: Signal<Option<Tools>>,
    source: Signal<PathBuf>,
    opened: Signal<u64>,
    message: Signal<String>,
    pan: PanState,
}

#[derive(Clone, Copy)]
struct PanState {
    found: Signal<Vec<Range<Duration>>>,
    composite: Signal<Option<Composite>>,
    masks: Signal<Vec<Area>>,
    selected: Signal<usize>,
    view: Signal<PanView>,
    outlined: Signal<bool>,
    busy: Signal<bool>,
}

impl PanState {
    fn new() -> Self {
        Self {
            found: signal(Vec::new()),
            composite: signal(None),
            masks: signal(Vec::new()),
            selected: signal(0),
            view: signal(PanView {
                x: 0,
                y: 0,
                step: 1,
            }),
            outlined: signal(false),
            busy: signal(false),
        }
    }

    fn clear(self) {
        self.found.set(Vec::new());
        self.composite.set(None);
        self.masks.set(Vec::new());
        self.selected.set(0);
    }
}

impl Workspace {
    fn open(&self, path: PathBuf, capture: Option<CaptureSummary>) {
        match self.load(&path, capture.as_ref()) {
            Ok(()) => {
                self.message.set(path.display().to_string());
                self.tab.set(EDIT);
            }
            Err(error) => self.message.set(error),
        }
    }

    fn open_for_pan(&self, path: PathBuf) {
        self.open(path, None);
        if self.tab.get_untracked() == EDIT {
            self.tab.set(PAN);
        }
    }

    fn load(&self, path: &std::path::Path, capture: Option<&CaptureSummary>) -> Result<(), String> {
        let tools = self.client.tools().map_err(|e| e.to_string())?;
        let document = open(&tools, path, capture).map_err(|e| e.to_string())?;
        self.tools.set(Some(tools));
        self.source.set(path.to_owned());
        self.document.set(Some(document));
        self.pan.clear();
        self.opened.update(|serial| *serial += 1);
        Ok(())
    }

    fn open_capture(&self, id: i64) {
        match self.client.capture(id) {
            Ok(capture) => self.open(capture.path.clone(), Some(capture)),
            Err(error) => self.message.set(error.to_string()),
        }
    }
}

fn line() -> Div {
    div().flex().flex_row().items_center().gap(12.0_f32)
}

fn section(title: &str) -> Div {
    card()
        .flex()
        .flex_col()
        .gap(10.0_f32)
        .child(heading(title.to_owned()))
}

fn page() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(14.0_f32)
        .p(18.0_f32)
        .h_full()
        .overflow_y_scroll()
}

pub fn root(client: Client, capture: Option<i64>) -> Div {
    let workspace = Workspace {
        client,
        tab: signal(if capture.is_some() { EDIT } else { SETTINGS }),
        document: signal(None),
        tools: signal(None),
        source: signal(PathBuf::new()),
        opened: signal(0),
        message: signal(String::new()),
        pan: PanState::new(),
    };
    if let Some(id) = capture {
        workspace.open_capture(id);
    }
    let dropped = workspace.clone();
    let (editing, stitching) = (workspace.clone(), workspace.clone());
    let (listing, configuring) = (workspace.clone(), workspace.clone());
    let message = workspace.message;
    let marked = workspace.clone();
    let introduction = onboarding::onboarding(workspace.client.clone(), message);
    div()
        .flex()
        .flex_col()
        .h_full()
        .on_drop_files(move |paths, _| {
            if let Some(path) = paths.first() {
                dropped.open(path.clone(), None);
            }
        })
        .child(introduction)
        .child(
            tabs(
                workspace.tab,
                vec![
                    tab("編集", move || editor::editor(editing.clone())),
                    tab("パン合成", move || pan::pan(stitching.clone())),
                    tab("最近の撮影", move || library::library(listing.clone())),
                    tab("ブックマーク", move || {
                        bookmarks::bookmarks(marked.clone())
                    }),
                    tab("設定", move || {
                        settings::settings(configuring.client.clone())
                    }),
                ],
            )
            .flex_1()
            .min_h(0.0_f32),
        )
        .child(div().p(8.0_f32).child(text(move || message.get())))
}
