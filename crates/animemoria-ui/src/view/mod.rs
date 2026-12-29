mod canvas;
mod editor;
mod library;
mod settings;

use std::path::PathBuf;

use animemoria_ipc::{CaptureSummary, Tools};
use animemoria_ui::{Client, Document, open};
use anti_webui::prelude::*;

const EDIT: usize = 0;
const SETTINGS: usize = 2;

#[derive(Clone)]
struct Workspace {
    client: Client,
    tab: Signal<usize>,
    document: Signal<Option<Document>>,
    tools: Signal<Option<Tools>>,
    source: Signal<PathBuf>,
    opened: Signal<u64>,
    message: Signal<String>,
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

    fn load(&self, path: &std::path::Path, capture: Option<&CaptureSummary>) -> Result<(), String> {
        let tools = self.client.tools().map_err(|e| e.to_string())?;
        let document = open(&tools, path, capture).map_err(|e| e.to_string())?;
        self.tools.set(Some(tools));
        self.source.set(path.to_owned());
        self.document.set(Some(document));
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
    };
    if let Some(id) = capture {
        workspace.open_capture(id);
    }
    let dropped = workspace.clone();
    let (editing, listing, configuring) = (workspace.clone(), workspace.clone(), workspace.clone());
    let message = workspace.message;
    div()
        .flex()
        .flex_col()
        .h_full()
        .on_drop_files(move |paths, _| {
            if let Some(path) = paths.first() {
                dropped.open(path.clone(), None);
            }
        })
        .child(
            tabs(
                workspace.tab,
                vec![
                    tab("編集", move || editor::editor(editing.clone())),
                    tab("最近の撮影", move || library::library(listing.clone())),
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
