use animemoria_core::{Action, Settings};
use animemoria_ui::{Chord, Client, Form, apply_appearance, chord};
use anti_webui::prelude::*;

use super::chrome::rule;

#[derive(Clone, Copy)]
struct Fields {
    folder: Signal<String>,
    save_root: Signal<String>,
    length: Signal<f32>,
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
            folder: signal(form.save_root.clone()),
            save_root: signal(form.save_root.clone()),
            length: signal(form.replay_seconds),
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
        batch(|| {
            self.folder.set(form.save_root.clone());
            self.save_root.set(form.save_root.clone());
            self.length.set(form.replay_seconds);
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
        });
    }

    fn form(self) -> Form {
        Form {
            save_root: self.save_root.get(),
            replay_seconds: self.replay.get(),
            bitrate_mbps: self.bitrate.get(),
            candidate_seconds: self.candidates.get(),
            delete_source_on_save: self.replacing.get(),
            aspect: Form::ASPECTS[self.aspect.get()].0,
            edit_immediately: self.immediately.get(),
            theme: Form::APPEARANCES[self.theme.get()].0,
            telemetry_enabled: self.statistics.get(),
            shortcuts: Form::SHORTCUTS
                .iter()
                .zip(self.shortcuts)
                .map(|((action, _), keys)| (*action, keys.get()))
                .collect(),
        }
    }

    fn enter_folder(self) {
        self.save_root.set(self.folder.get_untracked());
    }

    fn release_length(self) {
        self.replay.set(self.length.get_untracked());
    }
}

fn row(label: impl IntoView, control: impl IntoView) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(12.0_f32)
        .px(12.0_f32)
        .h(42.0_f32)
        .child(label)
        .child(control)
}

fn named(label: &'static str) -> Div {
    div().flex_none().child(text(label))
}

fn explained(label: &'static str, hint: &'static str) -> Div {
    tooltip(named(label), hint)
}

fn group(title: &'static str, rows: impl IntoIterator<Item = Div>) -> Div {
    let frame = div()
        .flex()
        .flex_col()
        .rounded(8.0_f32)
        .border(1.0_f32)
        .dyn_style(|style| style.bg(theme().surface).border_color(theme().border));
    let frame = rows
        .into_iter()
        .enumerate()
        .fold(frame, |frame, (index, row)| {
            if index == 0 {
                frame.child(row)
            } else {
                frame.child(rule()).child(row)
            }
        });
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .child(
            div()
                .px(4.0_f32)
                .text_size(12.0_f32)
                .dyn_style(|style| style.text_color(theme().text_muted))
                .child(text(title)),
        )
        .child(frame)
}

fn segments(chosen: Signal<usize>, labels: impl IntoIterator<Item = &'static str>) -> Div {
    let track = div()
        .flex()
        .flex_row()
        .flex_none()
        .gap(2.0_f32)
        .p(2.0_f32)
        .rounded(8.0_f32)
        .dyn_style(|style| style.bg(theme().page));
    labels
        .into_iter()
        .enumerate()
        .fold(track, |track, (index, label)| {
            track.child(
                quiet_button(label)
                    .py(3.0_f32)
                    .on_click(move |_| chosen.set(index))
                    .dyn_style(move |style| {
                        if chosen.get() == index {
                            style.bg(theme().accent).text_color(theme().on_accent)
                        } else {
                            style
                        }
                    }),
            )
        })
}

fn folder(fields: Fields) -> Div {
    let choose = button("選択…").on_click(move |_| {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            fields.folder.set(path.to_string_lossy().into_owned());
            fields.enter_folder();
        }
    });
    let path = text_field(fields.folder)
        .flex_1()
        .min_w(0.0_f32)
        .on_submit(move |_| fields.enter_folder())
        .on_focus_change(move |focused| {
            if !focused {
                fields.enter_folder();
            }
        });
    row(
        named("保存先"),
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w(0.0_f32)
            .items_center()
            .gap(8.0_f32)
            .child(path)
            .child(choose),
    )
}

fn length(fields: Fields) -> Div {
    let track = div()
        .w(150.0_f32)
        .on_pointer_up(move |_| fields.release_length())
        .on_key_up(move |_| fields.release_length())
        .child(slider(fields.length, 5.0_f32, 60.0_f32).w_full());
    let seconds = div()
        .flex()
        .justify_end()
        .w(40.0_f32)
        .child(text(move || format!("{:.0} 秒", fields.length.get())));
    row(
        named("リプレイ長"),
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(8.0_f32)
            .child(track)
            .child(seconds),
    )
}

fn bitrate(value: Signal<u32>) -> Div {
    let presets = Settings::BITRATES_MBPS
        .iter()
        .map(|&preset| (preset, format!("{preset} Mbps")))
        .collect();
    row(named("ビットレート"), select(value, presets))
}

fn candidates(value: Signal<f64>) -> Div {
    let presets = Settings::CANDIDATE_SECONDS
        .iter()
        .map(|&preset| (preset, format!("前後 {preset} 秒")))
        .collect();
    row(named("コマ選択範囲"), select(value, presets))
}

fn hold(client: &Client, waiting: Signal<bool>, message: Signal<String>, held: bool) {
    if waiting.get_untracked() == held {
        return;
    }
    waiting.set(held);
    if let Err(error) = client.hold_shortcuts(held) {
        message.set(error.to_string());
    }
}

fn recorder(client: Client, value: Signal<String>, message: Signal<String>) -> Div {
    let waiting = signal(false);
    let holding = client.clone();
    let blurred = client.clone();
    let closing = client.clone();
    let inactive = client.clone();
    on_close_request(move |_| hold(&closing, waiting, message, false));
    effect(move || {
        if !window_active() {
            untrack(|| hold(&inactive, waiting, message, false));
        }
    });
    button(move || {
        if waiting.get() {
            "キーを入力…".to_owned()
        } else {
            value.get()
        }
    })
    .min_w(150.0_f32)
    .on_click(move |_| hold(&holding, waiting, message, true))
    .on_focus_change(move |focused| {
        if !focused {
            hold(&blurred, waiting, message, false);
        }
    })
    .on_key_down(move |event| {
        if !waiting.get_untracked() {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        match chord(&event.key, event.modifiers) {
            Chord::Waiting => {}
            Chord::Cancelled => hold(&client, waiting, message, false),
            Chord::Unusable => message.set("このキーは使えません".to_owned()),
            Chord::Keys(keys) => {
                message.set(String::new());
                hold(&client, waiting, message, false);
                value.set(keys);
            }
        }
    })
}

fn capturing(fields: Fields) -> Div {
    group(
        "撮影・録画",
        [
            folder(fields),
            row(
                named("比率"),
                segments(fields.aspect, Form::ASPECTS.map(|(_, label)| label)),
            ),
            candidates(fields.candidates),
            length(fields),
            bitrate(fields.bitrate),
            row(named("撮影後に編集"), switch(fields.immediately)),
            row(
                explained("保存時に元をゴミ箱へ", "保存後に元をゴミ箱へ移動"),
                switch(fields.replacing),
            ),
        ],
    )
}

fn keys(client: &Client, fields: Fields, message: Signal<String>) -> Div {
    group(
        "ショートカット",
        Form::SHORTCUTS
            .iter()
            .zip(fields.shortcuts)
            .map(|((_, label), value)| row(named(label), recorder(client.clone(), value, message))),
    )
}

fn general(fields: Fields) -> Div {
    group(
        "一般",
        [
            row(
                named("外観"),
                segments(fields.theme, Form::APPEARANCES.map(|(_, label)| label)),
            ),
            row(
                explained("匿名統計を送信", "画像と動画は送りません"),
                switch(fields.statistics),
            ),
        ],
    )
}

fn apply_changes(client: Client, fields: Fields, message: Signal<String>) {
    effect(move || {
        let form = fields.form();
        untrack(|| match client.commit(&form) {
            Ok(Some(next)) => {
                message.set(String::new());
                apply_appearance(next.theme);
            }
            Ok(None) => {}
            Err(error) => {
                message.set(error);
                if let Ok(current) = client.settings() {
                    fields.fill(&Form::new(&current));
                }
            }
        });
    });
}

fn form(client: Client, settings: Settings) -> Div {
    let fields = Fields::new(&Form::new(&settings));
    let message = signal(String::new());
    apply_changes(client.clone(), fields, message);
    let reset = quiet_button("初期値に戻す")
        .flex_none()
        .dyn_style(|style| style.text_color(theme().text_muted))
        .on_click(move |_| {
            message.set(String::new());
            fields.fill(&Form::new(&Settings::default()));
        });
    let content = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(14.0_f32)
        .p(14.0_f32)
        .overflow_y_scroll()
        .child(capturing(fields))
        .child(keys(&client, fields, message))
        .child(general(fields));
    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(12.0_f32)
        .px(14.0_f32)
        .pb(12.0_f32)
        .child(
            div()
                .flex_1()
                .min_w(0.0_f32)
                .text_size(12.0_f32)
                .dyn_style(|style| style.text_color(theme().danger))
                .child(text(move || message.get())),
        )
        .child(reset);
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(content)
        .child(footer)
}

pub(super) fn settings(client: Client) -> Div {
    match client.settings() {
        Ok(settings) => form(client, settings),
        Err(error) => div().p(12.0_f32).child(text(error.to_string())),
    }
}
