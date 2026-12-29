use std::path::PathBuf;

use animemoria_ipc::CaptureSummary;
use anti_webui::prelude::*;

use super::{Workspace, line, page, section};

fn kind(name: &str) -> &'static str {
    match name {
        "screenshot" => "静止画",
        "replay" => "リプレイ",
        "recording" => "録画",
        "gif" => "GIF",
        _ => "その他",
    }
}

fn row(workspace: Workspace, capture: CaptureSummary) -> Div {
    let name = capture
        .path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let folder = capture
        .path
        .parent()
        .and_then(|p| p.file_name())
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let id = capture.id;
    line()
        .child(button("開く").on_click(move |_| workspace.open_capture(id)))
        .child(div().w(90.0).child(text(kind(&capture.kind))))
        .child(text(format!("{folder}/{name}")))
}

fn listed(workspace: &Workspace) -> Vec<CaptureSummary> {
    match workspace.client.captures() {
        Ok(captures) => captures,
        Err(error) => {
            workspace.message.set(error.to_string());
            Vec::new()
        }
    }
}

pub(super) fn library(workspace: Workspace) -> Div {
    let captures = signal(listed(&workspace));
    let file = signal(String::new());
    let (opening, refreshing, rows) = (workspace.clone(), workspace.clone(), workspace);
    page()
        .child(
            section("ファイルを開く（ウィンドウへのドロップも可）").child(
                line()
                    .child(text_input().value(file).w(440.0).border(1.0_f32))
                    .child(button("開く").on_click(move |_| {
                        let path = file.get_untracked();
                        opening.open(PathBuf::from(path.trim().trim_matches('"')), None);
                    })),
            ),
        )
        .child(
            section("最近の撮影")
                .child(button("一覧を更新").on_click(move |_| captures.set(listed(&refreshing))))
                .child(for_each(
                    move || captures.get(),
                    |capture| capture.id,
                    move |capture| row(rows.clone(), capture),
                )),
        )
}
