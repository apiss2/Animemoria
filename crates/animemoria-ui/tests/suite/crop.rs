use animemoria_core::{PixelRect, Size};
use animemoria_ui::{Crop, CropDrag, Grip, Shape};

const BOUNDS: Size = Size {
    width: 1920,
    height: 1080,
};

fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn corner(right: bool, bottom: bool) -> Grip {
    Grip::Corner { right, bottom }
}

fn framed() -> Crop {
    Crop::new(BOUNDS, rect(400, 300, 640, 360))
}

#[test]
fn corners_come_before_edges_and_edges_before_the_inside() {
    let cases = [
        ((400.0, 300.0), corner(false, false)),
        ((1040.0, 300.0), corner(true, false)),
        ((400.0, 660.0), corner(false, true)),
        ((1040.0, 660.0), corner(true, true)),
        ((390.0, 480.0), Grip::Left),
        ((1055.0, 480.0), Grip::Right),
        ((720.0, 290.0), Grip::Top),
        ((720.0, 670.0), Grip::Bottom),
        ((720.0, 480.0), Grip::Move),
        ((390.0, 900.0), Grip::Move),
        ((1200.0, 290.0), Grip::Move),
    ];
    for (at, grip) in cases {
        assert_eq!(framed().grip(at, 20.0), grip, "{at:?}");
    }
    let whole = Crop::full(BOUNDS);
    assert_eq!(whole.grip((0.0, 540.0), 20.0), Grip::Left);
    assert_eq!(whole.grip((960.0, 1080.0), 20.0), Grip::Bottom);
    assert_eq!(whole.grip((1920.0, 0.0), 20.0), corner(true, false));
    let tiny = Crop::new(BOUNDS, rect(100, 100, 30, 30));
    assert_eq!(tiny.grip((115.0, 115.0), 20.0), Grip::Move);
}

#[test]
fn a_free_edge_moves_alone_and_stays_in_the_picture() {
    let cases = [
        (Grip::Left, (100.0, 55.0), rect(500, 300, 540, 360)),
        (Grip::Left, (-900.0, 0.0), rect(0, 300, 1040, 360)),
        (Grip::Right, (5000.0, 0.0), rect(400, 300, 1520, 360)),
        (Grip::Right, (-5000.0, 0.0), rect(400, 300, 16, 360)),
        (Grip::Top, (55.0, -50.0), rect(400, 250, 640, 410)),
        (Grip::Top, (0.0, 5000.0), rect(400, 644, 640, 16)),
        (Grip::Bottom, (0.0, 5000.0), rect(400, 300, 640, 780)),
    ];
    for (grip, by, expected) in cases {
        assert_eq!(
            framed().dragged(grip, by).rect(),
            expected,
            "{grip:?} {by:?}"
        );
    }
}

#[test]
fn a_locked_edge_keeps_the_ratio_around_the_middle() {
    let mut crop = framed();
    crop.lock(true);
    let cases = [
        (Grip::Right, (160.0, 0.0), rect(400, 255, 800, 450)),
        (Grip::Left, (320.0, 0.0), rect(720, 390, 320, 180)),
        (Grip::Bottom, (0.0, 90.0), rect(320, 300, 800, 450)),
        (Grip::Top, (0.0, 180.0), rect(560, 480, 320, 180)),
        (Grip::Right, (5000.0, 0.0), rect(400, 53, 1520, 855)),
        (Grip::Bottom, (0.0, 5000.0), rect(27, 300, 1387, 780)),
        (Grip::Right, (-5000.0, 0.0), rect(400, 472, 28, 16)),
    ];
    for (grip, by, expected) in cases {
        assert_eq!(crop.dragged(grip, by).rect(), expected, "{grip:?} {by:?}");
    }
    let mut whole = Crop::full(BOUNDS);
    whole.shape(Shape::Wide);
    assert_eq!(
        whole.dragged(Grip::Left, (960.0, 0.0)).rect(),
        rect(960, 270, 960, 540)
    );
}

#[test]
fn the_pointer_finds_what_it_would_take_hold_of() {
    let area = (992.0, 572.0);
    let hover = |at| CropDrag::hover(framed(), area, at, 1.0);
    assert_eq!(hover((216.0, 166.0)), Some(corner(false, false)));
    assert_eq!(hover((201.0, 256.0)), Some(Grip::Left));
    assert_eq!(hover((376.0, 256.0)), Some(Grip::Move));
    assert_eq!(hover((816.0, 516.0)), None);
    assert_eq!(hover((191.0, 256.0)), None);
    let doubled = CropDrag::hover(framed(), (1024.0, 604.0), (207.0, 272.0), 2.0);
    assert_eq!(doubled, Some(Grip::Left));
}

#[test]
fn the_handles_around_a_whole_picture_are_taken_from_the_margin() {
    let area = (992.0, 572.0);
    let drag = |from, to| {
        CropDrag::begin(Crop::full(BOUNDS), area, from, 1.0)
            .to(to)
            .rect()
    };
    assert_eq!(
        drag((13.0, 286.0), (113.0, 286.0)),
        rect(200, 0, 1720, 1080)
    );
    assert_eq!(drag((496.0, 13.0), (496.0, 63.0)), rect(0, 100, 1920, 980));
    assert_eq!(drag((979.0, 559.0), (879.0, 509.0)), rect(0, 0, 1720, 980));
}
