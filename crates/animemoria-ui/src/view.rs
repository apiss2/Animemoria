use animemoria_core::{Action, Settings};
use animemoria_ipc::ResidentState;
use animemoria_ui::{Client, Form};
use anti_webui::prelude::*;

#[derive(Clone, Copy)]
struct Fields {
    save_root: Signal<String>,
    delay: Signal<f32>,
    replay: Signal<f32>,
    bitrate: Signal<f32>,
    aspect: Signal<usize>,
    clipboard: Signal<bool>,
    immediately: Signal<bool>,
    shortcuts: [Signal<String>; 5],
}

impl Fields {
    fn new(form: &Form) -> Self {
        let aspect = Form::ASPECTS
            .iter()
            .position(|(aspect, _)| *aspect == form.aspect);
        let keys = |(action, _): (Action, &str)| {
            signal(form.shortcuts.get(&action).cloned().unwrap_or_default())
        };
        Self {
            save_root: signal(form.save_root.clone()),
            delay: signal(form.delay_seconds),
            replay: signal(form.replay_seconds),
            bitrate: signal(form.bitrate_mbps),
            aspect: signal(aspect.unwrap_or(0)),
            clipboard: signal(form.copy_to_clipboard),
            immediately: signal(form.edit_immediately),
            shortcuts: Form::SHORTCUTS.map(keys),
        }
    }

    fn form(self) -> Form {
        Form {
            save_root: self.save_root.get_untracked(),
            delay_seconds: self.delay.get_untracked(),
            replay_seconds: self.replay.get_untracked(),
            bitrate_mbps: self.bitrate.get_untracked(),
            aspect: Form::ASPECTS[self.aspect.get_untracked()].0,
            copy_to_clipboard: self.clipboard.get_untracked(),
            edit_immediately: self.immediately.get_untracked(),
            shortcuts: Form::SHORTCUTS
                .iter()
                .zip(self.shortcuts)
                .map(|((action, _), keys)| (*action, keys.get_untracked()))
                .collect(),
        }
    }
}

fn describe(state: &ResidentState) -> String {
    let mut lines = vec![if state.replaying {
        "状態: リプレイ稼働中".to_owned()
    } else {
        "状態: 待機中".to_owned()
    }];
    if let Some(title) = &state.locked_window {
        lines.push(format!("ロック中: {title}"));
    }
    if let Some(problem) = &state.problem {
        lines.push(problem.clone());
    }
    lines.join("\n")
}

fn status(client: &Client) -> String {
    client
        .state()
        .map_or_else(|error| error.to_string(), |state| describe(&state))
}

fn line() -> Div {
    div().flex().flex_row().items_center().gap(12.0_f32)
}

fn labelled(label: &str, control: impl IntoView) -> Div {
    line()
        .child(div().w(220.0).child(text(label.to_owned())))
        .child(control)
}

fn field(value: Signal<String>, width: f32) -> TextInput {
    text_input()
        .value(value)
        .w(width)
        .px(8.0_f32)
        .py(4.0_f32)
        .rounded(6.0_f32)
        .border(1.0_f32)
        .border_color(rgb(0xc4c9d1))
}

fn amount(label: &str, value: Signal<f32>, range: (f32, f32), unit: &'static str) -> Div {
    let digits = usize::from(range.1 < 1.0) * 2;
    labelled(label, slider(value, range.0, range.1).w(260.0))
        .child(text(move || format!("{:.digits$}{unit}", value.get())))
}

fn section(title: &str) -> Div {
    card()
        .flex()
        .flex_col()
        .gap(10.0_f32)
        .child(heading(title.to_owned()))
}

fn saving(fields: Fields) -> Div {
    let aspects = Form::ASPECTS
        .iter()
        .enumerate()
        .fold(line(), |row, (index, (_, label))| {
            row.child(radio(fields.aspect, index, *label))
        });
    section("保存")
        .child(labelled(
            "保存先（相対はピクチャ内）",
            field(fields.save_root, 360.0_f32),
        ))
        .child(labelled("比率", aspects))
        .child(labelled("クリップボードへコピー", switch(fields.clipboard)))
        .child(labelled("撮影直後に画面を開く", switch(fields.immediately)))
}

fn recording(fields: Fields) -> Div {
    section("撮影と録画")
        .child(amount("遅延補正", fields.delay, (0.0, 0.5), " 秒"))
        .child(amount("リプレイの長さ", fields.replay, (5.0, 60.0), " 秒"))
        .child(amount(
            "ビットレート",
            fields.bitrate,
            (12.0, 50.0),
            " Mbps",
        ))
}

fn keys(fields: Fields) -> Div {
    Form::SHORTCUTS.iter().zip(fields.shortcuts).fold(
        section("ショートカット"),
        |section, ((_, label), value)| section.child(labelled(label, field(value, 220.0_f32))),
    )
}

fn apply(client: &Client, current: Signal<Settings>, fields: Fields) -> Result<(), String> {
    let next = fields
        .form()
        .apply(&current.get_untracked())
        .map_err(|error| error.to_string())?;
    client.update(&next).map_err(|error| error.to_string())?;
    current.set(next);
    Ok(())
}

fn editor(client: Client, settings: Settings) -> Div {
    let fields = Fields::new(&Form::new(&settings));
    let current = signal(settings);
    let state = signal(status(&client));
    let message = signal(String::new());
    let (applying, refreshing) = (client.clone(), client);
    let save = primary_button("適用").on_click(move |_| {
        let outcome = apply(&applying, current, fields);
        message.set(outcome.err().unwrap_or_else(|| "適用しました".to_owned()));
        state.set(status(&applying));
    });
    let refresh = button("状態を更新").on_click(move |_| state.set(status(&refreshing)));
    page()
        .child(text(move || state.get()))
        .child(saving(fields))
        .child(recording(fields))
        .child(keys(fields))
        .child(
            line()
                .child(save)
                .child(refresh)
                .child(text(move || message.get())),
        )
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

pub fn root(client: Client) -> Div {
    match client.settings() {
        Ok(settings) => editor(client, settings),
        Err(error) => page().child(text(error.to_string())),
    }
}
