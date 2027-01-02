use anti_webui::prelude::*;

fn icon(shapes: impl IntoIterator<Item = svg::Shape>) -> Svg {
    svg()
        .view_box(0.0, 0.0, 18.0, 18.0)
        .w(18.0_f32)
        .h(18.0_f32)
        .flex_none()
        .pointer_events_none()
        .stroke(SvgPaint::CurrentColor)
        .stroke_width(1.6_f32)
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .fill_none()
        .children(shapes)
}

pub(super) fn crop() -> Svg {
    icon([svg::path("M5 1.5V13H16.5"), svg::path("M1.5 5H13V16.5")])
}

pub(super) fn save() -> Svg {
    icon([
        svg::path("M2.5 4Q2.5 2.5 4 2.5H12.5L15.5 5.5V14Q15.5 15.5 14 15.5H4Q2.5 15.5 2.5 14Z"),
        svg::path("M5.5 15.5V10.5H12.5V15.5"),
        svg::path("M6 2.5V6H11"),
    ])
}

pub(super) fn copy() -> Svg {
    icon([
        svg::rounded_rect(6.0, 6.0, 9.5, 9.5, 2.0),
        svg::path("M3 11.5V4.5Q3 3 4.5 3H11.5"),
    ])
}

pub(super) fn back() -> Svg {
    icon([
        svg::line(3.0, 9.0, 15.0, 9.0),
        svg::polyline([(8.0, 4.0), (3.0, 9.0), (8.0, 14.0)]),
    ])
}

pub(super) fn previous() -> Svg {
    icon([svg::polyline([(11.0, 4.0), (6.0, 9.0), (11.0, 14.0)])])
}

pub(super) fn next() -> Svg {
    icon([svg::polyline([(7.0, 4.0), (12.0, 9.0), (7.0, 14.0)])])
}

pub(super) fn panorama() -> Svg {
    icon([
        svg::path("M1.5 3.5Q9 6.5 16.5 3.5V14.5Q9 11.5 1.5 14.5Z"),
        svg::path("M7 5V13"),
        svg::path("M11 5V13"),
    ])
}

pub(super) fn recompose() -> Svg {
    icon([
        svg::path("M15 9A6 6 0 1 1 13.2 4.7"),
        svg::polyline([(13.6, 1.8), (13.4, 4.9), (10.3, 4.8)]),
    ])
}

pub(super) fn zoom_out() -> Svg {
    icon([svg::line(4.0, 9.0, 14.0, 9.0)])
}

pub(super) fn zoom_in() -> Svg {
    icon([
        svg::line(4.0, 9.0, 14.0, 9.0),
        svg::line(9.0, 4.0, 9.0, 14.0),
    ])
}

pub(super) fn fit() -> Svg {
    icon([
        svg::path("M2.5 6V2.5H6"),
        svg::path("M12 2.5H15.5V6"),
        svg::path("M15.5 12V15.5H12"),
        svg::path("M6 15.5H2.5V12"),
    ])
}

pub(super) fn still() -> Svg {
    icon([
        svg::rounded_rect(2.0, 3.0, 14.0, 12.0, 2.0),
        svg::circle(6.2, 7.0, 1.3),
        svg::polyline([
            (3.5, 13.5),
            (8.0, 10.0),
            (10.5, 12.0),
            (13.0, 9.0),
            (15.5, 11.5),
        ]),
    ])
}

pub(super) fn trash() -> Svg {
    icon([
        svg::path("M3 5H15"),
        svg::path("M7 5V3H11V5"),
        svg::path("M4.5 5L5.5 15.5H12.5L13.5 5"),
        svg::path("M7.5 8V12.5"),
        svg::path("M10.5 8V12.5"),
    ])
}
