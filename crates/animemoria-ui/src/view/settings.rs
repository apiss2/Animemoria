use animemoria_core::{Action, Settings};
use animemoria_ui::{Client, Form};
use anti_webui::prelude::*;

use super::{column, line, page};

#[derive(Clone, Copy)]
struct Fields {
    save_root: Signal<String>,
    delay: Signal<f32>,
    replay: Signal<f32>,
    lead: Signal<f32>,
    bitrate: Signal<f32>,
    aspect: Signal<usize>,
    clipboard: Signal<bool>,
    immediately: Signal<bool>,
    shortcuts: [Signal<String>; 7],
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
            lead: signal(form.record_lead_seconds),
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
            record_lead_seconds: self.lead.get_untracked(),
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

fn labelled(label: &str, control: impl IntoView) -> Div {
    line()
        .child(div().w(150.0).child(text(label.to_owned())))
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
    labelled(label, slider(value, range.0, range.1).w(240.0)).child(text(move || {
        let step = 10_f32.powi(digits as i32);
        format!("{:.digits$}{unit}", (value.get() * step).round() / step)
    }))
}

fn saving(fields: Fields) -> Div {
    let aspects = Form::ASPECTS
        .iter()
        .enumerate()
        .fold(line(), |row, (index, (_, label))| {
            row.child(radio(fields.aspect, index, *label))
        });
    column()
        .child(labelled("保存先", field(fields.save_root, 300.0_f32)))
        .child(labelled("比率", aspects))
        .child(labelled("クリップボード", switch(fields.clipboard)))
        .child(labelled("撮影後に編集", switch(fields.immediately)))
}

fn recording(fields: Fields) -> Div {
    column()
        .child(amount("遅延補正", fields.delay, (0.0, 0.5), " 秒"))
        .child(amount("リプレイ長", fields.replay, (5.0, 60.0), " 秒"))
        .child(amount("録画の遡り", fields.lead, (0.0, 10.0), " 秒"))
        .child(amount(
            "ビットレート",
            fields.bitrate,
            (12.0, 50.0),
            " Mbps",
        ))
}

fn keys(fields: Fields) -> Div {
    Form::SHORTCUTS
        .iter()
        .zip(fields.shortcuts)
        .fold(column(), |rows, ((_, label), value)| {
            rows.child(labelled(label, field(value, 220.0_f32)))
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
    let save = primary_button("適用").on_click(move |_| {
        let outcome = apply(&client, fields);
        message.set(outcome.err().unwrap_or_else(|| "適用しました".to_owned()));
    });
    page()
        .child(saving(fields))
        .child(recording(fields))
        .child(keys(fields))
        .child(line().child(save).child(text(move || message.get())))
}

pub(super) fn settings(client: Client) -> Div {
    match client.settings() {
        Ok(settings) => form(client, settings),
        Err(error) => page().child(text(error.to_string())),
    }
}
