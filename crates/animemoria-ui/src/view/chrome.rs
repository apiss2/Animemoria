use animemoria_ui::Palette;
use anti_webui::prelude::*;

fn quiet_sheet(theme: &Theme) -> Sheet {
    let icon = Palette::matching(theme).icon;
    Sheet::new(|s| {
        s.bg(Color::TRANSPARENT)
            .text_color(icon)
            .cursor(CursorIcon::Pointer)
    })
    .hover(|s| s.bg(theme.hover))
    .active(|s| s.bg(theme.pressed))
    .focus_visible(|s| focus_ring(s, theme))
}

fn selected_sheet(theme: &Theme) -> Sheet {
    let icon = Palette::matching(theme).icon;
    Sheet::new(|s| {
        s.bg(theme.selected)
            .text_color(icon)
            .cursor(CursorIcon::Pointer)
    })
    .active(|s| s.bg(theme.pressed))
    .focus_visible(|s| focus_ring(s, theme))
}

fn primary_sheet(theme: &Theme) -> Sheet {
    Sheet::new(|s| {
        s.bg(theme.accent)
            .text_color(theme.on_accent)
            .cursor(CursorIcon::Pointer)
    })
    .hover(|s| s.bg(theme.accent_hover))
    .active(|s| s.bg(theme.accent_pressed))
    .focus_visible(|s| focus_ring(s, theme))
}

fn pressable(
    sheet: impl Fn() -> std::rc::Rc<Sheet> + 'static,
    content: impl IntoView,
    pressed: impl Fn() + 'static,
) -> Div {
    div()
        .access(|a| a.role(Role::Button))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(32.0_f32)
        .min_w(32.0_f32)
        .rounded(6.0_f32)
        .select_none()
        .focusable()
        .sheet(sheet)
        .on_click(move |_| pressed())
        .child(content)
}

pub(super) fn tool(
    content: impl IntoView,
    name: &'static str,
    pressed: impl Fn() + 'static,
) -> Div {
    tooltip(pressable(|| themed(quiet_sheet), content, pressed), name)
}

pub(super) fn main_tool(
    content: impl IntoView,
    name: &'static str,
    pressed: impl Fn() + 'static,
) -> Div {
    tooltip(pressable(|| themed(primary_sheet), content, pressed), name)
}

pub(super) fn choice(label: &'static str, pressed: impl Fn() + 'static) -> Div {
    pressable(|| themed(quiet_sheet), text(label), pressed).px(10.0_f32)
}

fn indicator() -> Div {
    div()
        .absolute()
        .left(8.0_f32)
        .right(8.0_f32)
        .bottom(0.0_f32)
        .h(2.0_f32)
        .rounded(1.0_f32)
        .dyn_style(|s| s.bg(theme().accent))
}

pub(super) fn selectable(
    content: impl IntoView,
    marked: impl Fn() -> bool + Clone + 'static,
    pressed: impl Fn() + 'static,
) -> Div {
    let shown = marked.clone();
    let sheet = move || {
        themed(if marked() {
            selected_sheet
        } else {
            quiet_sheet
        })
    };
    pressable(sheet, content, pressed).child(show(shown, indicator))
}

pub(super) fn group() -> Div {
    div().flex().flex_row().items_center().gap(4.0_f32)
}

pub(super) fn separator() -> Div {
    div()
        .flex_none()
        .w(1.0_f32)
        .h(18.0_f32)
        .mx(4.0_f32)
        .dyn_style(|s| s.bg(Palette::current().bar_border))
}

pub(super) fn rule() -> Div {
    div()
        .flex_none()
        .w_full()
        .h(1.0_f32)
        .dyn_style(|s| s.bg(Palette::current().bar_border))
}

pub(super) fn strip(height: f32) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .w_full()
        .h(height)
        .px(8.0_f32)
        .gap(8.0_f32)
        .dyn_style(|s| s.bg(theme().page))
}

pub(super) fn top_bar(start: Div, middle: Div, end: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .child(
            strip(43.0)
                .child(
                    group()
                        .flex_1()
                        .min_w(0.0_f32)
                        .overflow_hidden()
                        .child(start),
                )
                .child(middle.flex_none())
                .child(group().flex_1().min_w(0.0_f32).justify_end().child(end)),
        )
        .child(rule())
}

pub(super) fn stage(content: impl IntoView) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h(0.0_f32)
        .w_full()
        .overflow_hidden()
        .dyn_style(|s| s.bg(Palette::current().canvas))
        .child(content)
}

pub(super) fn status(message: Signal<String>) -> Div {
    div()
        .whitespace_nowrap()
        .px(4.0_f32)
        .child(text(move || message.get()).dyn_style(|s| s.text_color(theme().text_muted)))
}
