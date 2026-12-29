use animemoria_ipc::BookmarkSummary;

pub fn bookmark_label(bookmark: &BookmarkSummary) -> String {
    let position = bookmark
        .position_seconds
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map(|seconds| clock(seconds as u64));
    [
        Some(bookmark.title.clone()),
        bookmark.episode.clone(),
        position,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("  ")
}

pub fn web_page(bookmark: &BookmarkSummary) -> Option<&str> {
    bookmark.url.as_deref().filter(|url| {
        ["https://", "http://"]
            .iter()
            .any(|scheme| url.starts_with(scheme))
    })
}

fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
