use animemoria_core::{Action, Settings};
use animemoria_ui::{Client, Form};
use anti_webui::prelude::*;

use super::{column, line};

fn page() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .p(12.0_f32)
        .overflow_y_scroll()
}

#[derive(Clone, Copy)]
struct Fields {
    save_root: Signal<String>,
    replay: Signal<f32>,
    bitrate: Signal<String>,
    aspect: Signal<usize>,
    immediately: Signal<bool>,
    shortcuts: [Signal<String>; 2],
}

fn aspect_of(form: &Form) -> usize {
    Form::ASPECTS
        .iter()
        .position(|(aspect, _)| *aspect == form.aspect)
        .unwrap_or(0)
}

fn keys_of(form: &Form, action: Action) -> String {
    form.shortcuts.get(&action).cloned().unwrap_or_default()
}

impl Fields {
    fn new(form: &Form) -> Self {
        Self {
            save_root: signal(form.save_root.clone()),
            replay: signal(form.replay_seconds),
            bitrate: signal(form.bitrate_mbps.clone()),
            aspect: signal(aspect_of(form)),
            immediately: signal(form.edit_immediately),
            shortcuts: Form::SHORTCUTS.map(|(action, _)| signal(keys_of(form, action))),
        }
    }

    fn fill(self, form: &Form) {
        self.save_root.set(form.save_root.clone());
        self.replay.set(form.replay_seconds);
        self.bitrate.set(form.bitrate_mbps.clone());
        self.aspect.set(aspect_of(form));
        self.immediately.set(form.edit_immediately);
        for ((action, _), keys) in Form::SHORTCUTS.iter().zip(self.shortcuts) {
            keys.set(keys_of(form, *action));
        }
    }

    fn form(self) -> Form {
        Form {
            save_root: self.save_root.get_untracked(),
            replay_seconds: self.replay.get_untracked(),
            bitrate_mbps: self.bitrate.get_untracked(),
            aspect: Form::ASPECTS[self.aspect.get_untracked()].0,
            edit_immediately: self.immediately.get_untracked(),
            shortcuts: Form::SHORTCUTS
                .iter()
                .zip(self.shortcuts)
                .map(|((action, _), keys)| (*action, keys.get_untracked()))
                .collect(),
        }
    }
}

fn labelled(label: &str, control: impl IntoView) -> Div {
    line()
        .child(div().w(110.0).flex_none().child(text(label.to_owned())))
        .child(control)
}

fn field(value: Signal<String>) -> TextInput {
    text_input()
        .value(value)
        .flex_1()
        .min_w(0.0_f32)
        .px(8.0_f32)
        .py(4.0_f32)
        .rounded(6.0_f32)
        .border(1.0_f32)
        .border_color(rgb(0xc4c9d1))
}

fn replay(value: Signal<f32>) -> Div {
    labelled("リプレイ長", slider(value, 5.0_f32, 60.0_f32).flex_1())
        .child(text(move || format!("{:.0} 秒", value.get())))
}

fn bitrate(value: Signal<String>) -> Div {
    let presets = Form::BITRATES
        .iter()
        .map(|preset| (preset.to_string(), preset.to_string()))
        .collect();
    labelled("ビットレート", select(value, presets))
        .child(field(value))
        .child(text("Mbps"))
}

fn saving(fields: Fields) -> Div {
    let aspects = Form::ASPECTS.iter().enumerate().fold(
        line().flex_1().justify_between().gap(4.0_f32),
        |row, (index, (_, label))| row.child(radio(fields.aspect, index, *label)),
    );
    column()
        .gap(8.0_f32)
        .child(labelled("保存先", field(fields.save_root)))
        .child(labelled("比率", aspects))
        .child(labelled("撮影後に編集", switch(fields.immediately)))
}

fn keys(fields: Fields) -> Div {
    Form::SHORTCUTS
        .iter()
        .zip(fields.shortcuts)
        .fold(column().gap(8.0_f32), |rows, ((_, label), value)| {
            rows.child(labelled(label, field(value)))
        })
}

fn apply(client: &Client, fields: Fields) -> Result<(), String> {
    let current = client.settings().map_err(|error| error.to_string())?;
    let next = fields
        .form()
        .apply(&current)
        .map_err(|error| error.to_string())?;
    client.update(&next).map_err(|error| error.to_string())
}

fn form(client: Client, settings: Settings) -> Div {
    let fields = Fields::new(&Form::new(&settings));
    let message = signal(String::new());
    let reset = button("初期値に戻す").on_click(move |_| {
        fields.fill(&Form::new(&Settings::default()));
        message.set(String::new());
    });
    let save = primary_button("適用").on_click(move |_| {
        let outcome = apply(&client, fields);
        message.set(outcome.err().unwrap_or_else(|| "適用しました".to_owned()));
    });
    let content = page()
        .flex_1()
        .child(saving(fields))
        .child(replay(fields.replay))
        .child(bitrate(fields.bitrate))
        .child(keys(fields));
    let footer = line()
        .justify_between()
        .p(12.0_f32)
        .child(reset)
        .child(text(move || message.get()))
        .child(save);
    div()
        .flex()
        .flex_col()
        .h_full()
        .child(content)
        .child(footer)
}

pub(super) fn settings(client: Client) -> Div {
    match client.settings() {
        Ok(settings) => form(client, settings),
        Err(error) => page().child(text(error.to_string())),
    }
}
