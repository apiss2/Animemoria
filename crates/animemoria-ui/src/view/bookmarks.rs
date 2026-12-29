use animemoria_ipc::BookmarkSummary;
use animemoria_ui::{bookmark_label, web_page};
use anti_webui::prelude::*;

use super::{Workspace, line, page, section};

fn listed(workspace: &Workspace) -> Vec<BookmarkSummary> {
    workspace.client.bookmarks().unwrap_or_else(|error| {
        workspace.message.set(error.to_string());
        Vec::new()
    })
}

fn visit(workspace: &Workspace, bookmark: &BookmarkSummary) {
    let outcome = web_page(bookmark)
        .ok_or_else(|| "開ける視聴ページがありません".to_owned())
        .and_then(|url| open::that_detached(url).map_err(|error| error.to_string()));
    if let Err(error) = outcome {
        workspace.message.set(error);
    }
}

fn row(
    workspace: Workspace,
    entries: Signal<Vec<BookmarkSummary>>,
    bookmark: BookmarkSummary,
) -> Div {
    let id = bookmark.id;
    let memo = signal(bookmark.memo.clone());
    let label = bookmark_label(&bookmark);
    let (saving, deleting) = (workspace.clone(), workspace.clone());
    let save = button("メモを保存").on_click(move |_| {
        let outcome = saving.client.set_memo(id, &memo.get_untracked());
        saving.message.set(match outcome {
            Ok(()) => "メモを保存しました".to_owned(),
            Err(error) => error.to_string(),
        });
    });
    let delete = button("削除").on_click(move |_| {
        if let Err(error) = deleting.client.delete_bookmark(id) {
            deleting.message.set(error.to_string());
        }
        entries.set(listed(&deleting));
    });
    card()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .child(text(label))
        .child(
            line()
                .child(
                    text_input()
                        .value(memo)
                        .w(440.0)
                        .px(8.0_f32)
                        .py(4.0_f32)
                        .border(1.0_f32),
                )
                .child(save),
        )
        .child(
            line()
                .child(button("視聴ページを開く").on_click(move |_| visit(&workspace, &bookmark)))
                .child(delete),
        )
}

pub(super) fn bookmarks(workspace: Workspace) -> Div {
    let entries = signal(listed(&workspace));
    let (refreshing, rows) = (workspace.clone(), workspace);
    page().child(
        section("シーンブックマーク")
            .child(button("一覧を更新").on_click(move |_| entries.set(listed(&refreshing))))
            .child(for_each(
                move || entries.get(),
                |bookmark| bookmark.id,
                move |bookmark| row(rows.clone(), entries, bookmark),
            )),
    )
}
