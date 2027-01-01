use animemoria_core::{Action, Settings};
use animemoria_ui::{Client, Form, apply_appearance};
use anti_webui::prelude::*;

use super::chrome::rule;
use super::{column, line};

fn body() -> Div {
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
    bitrate: Signal<u32>,
    candidates: Signal<f64>,
    replacing: Signal<bool>,
    aspect: Signal<usize>,
    immediately: Signal<bool>,
    theme: Signal<usize>,
    statistics: Signal<bool>,
    shortcuts: [Signal<String>; 2],
}

fn aspect_of(form: &Form) -> usize {
    Form::ASPECTS
        .iter()
        .position(|(aspect, _)| *aspect == form.aspect)
        .unwrap_or(0)
}

fn theme_of(form: &Form) -> usize {
    Form::APPEARANCES
        .iter()
        .position(|(appearance, _)| *appearance == form.theme)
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
            bitrate: signal(form.bitrate_mbps),
            candidates: signal(form.candidate_seconds),
            replacing: signal(form.delete_source_on_save),
            aspect: signal(aspect_of(form)),
            immediately: signal(form.edit_immediately),
            theme: signal(theme_of(form)),
            statistics: signal(form.telemetry_enabled),
            shortcuts: Form::SHORTCUTS.map(|(action, _)| signal(keys_of(form, action))),
        }
    }

    fn fill(self, form: &Form) {
        self.save_root.set(form.save_root.clone());
        self.replay.set(form.replay_seconds);
        self.bitrate.set(form.bitrate_mbps);
        self.candidates.set(form.candidate_seconds);
        self.replacing.set(form.delete_source_on_save);
        self.aspect.set(aspect_of(form));
        self.immediately.set(form.edit_immediately);
        self.theme.set(theme_of(form));
        self.statistics.set(form.telemetry_enabled);
        for ((action, _), keys) in Form::SHORTCUTS.iter().zip(self.shortcuts) {
            keys.set(keys_of(form, *action));
        }
    }

    fn form(self) -> Form {
        Form {
            save_root: self.save_root.get_untracked(),
            replay_seconds: self.replay.get_untracked(),
            bitrate_mbps: self.bitrate.get_untracked(),
            candidate_seconds: self.candidates.get_untracked(),
            delete_source_on_save: self.replacing.get_untracked(),
            aspect: Form::ASPECTS[self.aspect.get_untracked()].0,
            edit_immediately: self.immediately.get_untracked(),
            theme: Form::APPEARANCES[self.theme.get_untracked()].0,
            telemetry_enabled: self.statistics.get_untracked(),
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
        .child(div().w(150.0).flex_none().child(text(label.to_owned())))
        .child(control)
}

fn field(value: Signal<String>) -> TextInput {
    text_field(value).flex_1().min_w(0.0_f32)
}

fn options(chosen: Signal<usize>, labels: impl IntoIterator<Item = &'static str>) -> Div {
    labels
        .into_iter()
        .enumerate()
        .fold(line().flex_1(), |row, (index, label)| {
            row.child(radio(chosen, index, label))
        })
}

fn replay(value: Signal<f32>) -> Div {
    labelled("リプレイ長", slider(value, 5.0_f32, 60.0_f32).flex_1())
        .child(text(move || format!("{:.0} 秒", value.get())))
}

fn bitrate(value: Signal<u32>) -> Div {
    let presets = Settings::BITRATES_MBPS
        .iter()
        .map(|&preset| (preset, format!("{preset} Mbps")))
        .collect();
    labelled("ビットレート", select(value, presets))
}

fn candidates(value: Signal<f64>) -> Div {
    let presets = Settings::CANDIDATE_SECONDS
        .iter()
        .map(|&preset| (preset, format!("前後 {preset} 秒")))
        .collect();
    labelled("コマ選択範囲", select(value, presets))
}

fn saving(fields: Fields) -> Div {
    let aspects = options(fields.aspect, Form::ASPECTS.map(|(_, label)| label))
        .justify_between()
        .gap(4.0_f32);
    let themes = options(fields.theme, Form::APPEARANCES.map(|(_, label)| label));
    column()
        .gap(8.0_f32)
        .child(labelled("保存先", field(fields.save_root)))
        .child(labelled("比率", aspects))
        .child(labelled("外観", themes))
        .child(labelled("撮影後に編集", switch(fields.immediately)))
        .child(labelled("保存時に元をゴミ箱へ", switch(fields.replacing)))
        .child(labelled("匿名統計を送信", switch(fields.statistics)))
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
    client.update(&next).map_err(|error| error.to_string())?;
    apply_appearance(next.theme);
    Ok(())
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
    let content = body()
        .flex_1()
        .child(saving(fields))
        .child(replay(fields.replay))
        .child(bitrate(fields.bitrate))
        .child(candidates(fields.candidates))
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
        .size_full()
        .child(content)
        .child(rule())
        .child(footer)
}

pub(super) fn settings(client: Client) -> Div {
    match client.settings() {
        Ok(settings) => form(client, settings),
        Err(error) => body().child(text(error.to_string())),
    }
}
