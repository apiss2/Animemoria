use animemoria_ui::Client;
use anti_webui::prelude::*;

use super::section;

const GUIDE: [(&str, &str); 3] = [
    (
        "画面の取得",
        "Windows では追加の許可は不要です。macOS では「画面収録」の許可が必要です。",
    ),
    (
        "ブラウザ拡張機能",
        "拡張機能の管理画面でデベロッパーモードを有効にし、extension フォルダを読み込むと、作品名・話数・映像の位置が自動で使われます。",
    ),
    (
        "トレンド送信",
        "既定はオフです。同意しない限り何も送信しません。画像・動画・視聴ページの URL は送信しません。",
    ),
];

fn finish(client: &Client) -> Result<(), String> {
    let mut settings = client.settings().map_err(|error| error.to_string())?;
    settings.introduced = true;
    client.update(&settings).map_err(|error| error.to_string())
}

fn guide(client: Client, shown: Signal<bool>, message: Signal<String>) -> Div {
    let close = primary_button("はじめる").on_click(move |_| match finish(&client) {
        Ok(()) => shown.set(false),
        Err(error) => message.set(error),
    });
    GUIDE
        .iter()
        .fold(section("はじめに"), |section, (title, body)| {
            section
                .child(text((*title).to_owned()))
                .child(div().w(760.0).child(text((*body).to_owned())))
        })
        .child(close)
}

pub(super) fn onboarding(client: Client, message: Signal<String>) -> Div {
    let new = client.settings().is_ok_and(|settings| !settings.introduced);
    let shown = signal(new);
    div().px(18.0_f32).child(for_each(
        move || Vec::from_iter(shown.get().then_some(())),
        |_| 0,
        move |()| guide(client.clone(), shown, message),
    ))
}
