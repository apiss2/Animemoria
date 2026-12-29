use animemoria_stitch::{
    Alignment, Area, Canvas, Frame, Mode, Placement, Reason, StitchError, align, is_cut, segments,
};

const WIDTH: usize = 320;
const HEIGHT: usize = 200;
const COUNT: i64 = 10;

fn hash(x: i64, y: i64, seed: u64) -> u64 {
    let mut value = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(seed);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^ (value >> 31)
}

fn background(x: i64, y: i64, seed: u64) -> [u8; 3] {
    let blob = |size: i64, salt: u64| {
        let cell = |u: i64, v: i64, extra: u64| hash(u, v, seed.wrapping_add(salt + extra));
        let row = y.div_euclid(size);
        let skew = (cell(row, 0, 1) % size as u64) as i64;
        let column = (x + skew).div_euclid(size);
        let lift = (cell(column, 1, 2) % size as u64) as i64;
        cell(column, (y + lift).div_euclid(size), 0)
    };
    std::array::from_fn(|channel| {
        let channel = channel as u64 * 7;
        (blob(23, 10 + channel) % 170 + blob(7, 40 + channel) % 70) as u8
    })
}

type Path = fn(i64) -> (i64, i64);
type Paint = fn(i64, i64, i64) -> Option<[u8; 3]>;

#[derive(Clone, Copy)]
struct Scene {
    path: Path,
    over: Paint,
    noise: u64,
    holds: usize,
    size: (usize, usize),
}

const PLAIN: Scene = Scene {
    path: |i| (i * 17, 0),
    over: |_, _, _| None,
    noise: 0,
    holds: 1,
    size: (WIDTH, HEIGHT),
};

fn overlays(_: i64, x: i64, y: i64) -> Option<[u8; 3]> {
    let logo = (240..300).contains(&x) && (14..38).contains(&y);
    let subtitle = (80..240).contains(&x) && (168..186).contains(&y);
    let bars = y < 8 || y >= HEIGHT as i64 - 8;
    let checker = (x / 4 + y / 4) % 2 == 0;
    if bars {
        Some([0; 3])
    } else {
        (logo || subtitle).then_some(if checker { [250; 3] } else { [5; 3] })
    }
}

fn walker(index: i64, x: i64, y: i64) -> Option<[u8; 3]> {
    let left = 60 + index * 9;
    ((left..left + 36).contains(&x) && (70..150).contains(&y)).then_some([255, 0, 255])
}

fn frame(scene: Scene, seed: u64, index: i64) -> Frame {
    let (offset_x, offset_y) = (scene.path)(index);
    let (width, height) = scene.size;
    let rgb = (0..height as i64)
        .flat_map(|y| (0..width as i64).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            (scene.over)(index, x, y).unwrap_or_else(|| {
                let noise = (hash(x, y, index as u64 + 99) % (scene.noise + 1)) as u8;
                background(x + offset_x, y + offset_y, seed).map(|v| v.saturating_add(noise))
            })
        })
        .collect();
    Frame::new(width, height, rgb).unwrap()
}

fn frames(scene: Scene, seed: u64) -> Vec<Frame> {
    (0..COUNT)
        .flat_map(|index| std::iter::repeat_n(frame(scene, seed, index), scene.holds))
        .collect()
}

fn compose(frames: &[Frame], alignment: &Alignment, mode: &Mode) -> (usize, usize, Vec<u8>) {
    let canvas = Canvas::new(frames, &alignment.fixed, &alignment.placements, mode).unwrap();
    let (width, height) = canvas.size();
    (width, height, canvas.render((0, 0), (width, height), 1))
}

fn error_against_background(scene: Scene, seed: u64, mode: &Mode) -> f64 {
    let input = frames(scene, seed);
    let alignment = align(&input, &[]).unwrap();
    assert!(alignment.confident(), "{:?}", alignment.issues);
    let offsets: Vec<_> = (0..COUNT).map(scene.path).collect();
    let left = offsets.iter().map(|o| o.0).min().unwrap();
    let top = offsets.iter().map(|o| o.1).min().unwrap();
    let expected = (
        (offsets.iter().map(|o| o.0).max().unwrap() - left) as usize + scene.size.0,
        (offsets.iter().map(|o| o.1).max().unwrap() - top) as usize + scene.size.1,
    );
    let (width, height, rgba) = compose(&input, &alignment, mode);
    assert_eq!((width, height), expected);
    let (mut total, mut count) = (0.0, 0.0);
    let inset = 10;
    for y in inset..height - inset {
        for x in 0..width {
            let pixel = &rgba[(y * width + x) * 4..][..4];
            if pixel[3] == 0 || (scene.over)(0, 250, 0).is_some() && !(60..height - 60).contains(&y)
            {
                continue;
            }
            let truth = background(x as i64 + left, y as i64 + top, seed);
            for channel in 0..3 {
                total += f64::from(pixel[channel].abs_diff(truth[channel]));
                count += 1.0;
            }
        }
    }
    total / count
}

#[test]
fn pans_in_every_direction_and_speed_are_rebuilt_in_color() {
    let paths: [Path; 8] = [
        |i| (i * 17, 0),
        |i| (-i * 31, 0),
        |i| (0, i * 13),
        |i| (0, -i * 23),
        |i| (i * 16, i * 9),
        |i| (-i * 12, i * 18),
        |i| (i * i * 2, 0),
        |i| (i * i, i * i),
    ];
    for (index, path) in paths.into_iter().enumerate() {
        let scene = Scene { path, ..PLAIN };
        let error = error_against_background(scene, index as u64 * 1000 + 5, &Mode::Background);
        assert!(error < 1.0, "path {index}: {error}");
    }
}

#[test]
fn logos_subtitles_bars_noise_and_held_drawings_do_not_disturb_the_pan() {
    let overlaid = Scene {
        over: overlays,
        noise: 4,
        holds: 3,
        ..PLAIN
    };
    let error = error_against_background(overlaid, 41, &Mode::Background);
    assert!(error < 4.0, "{error}");
    let input = frames(overlaid, 41);
    let fixed = align(&input, &[]).unwrap().fixed;
    let still = |x: usize, y: usize| fixed[y * overlaid.size.0 + x];
    assert!(still(237, 20) && still(302, 20) && still(260, 11) && still(260, 40));
    let large = Scene {
        path: |i| (i * 101, i * 7),
        size: (1280, 720),
        noise: 3,
        ..PLAIN
    };
    let error = error_against_background(large, 8, &Mode::Background);
    assert!(error < 3.0, "{error}");
}

fn magenta(rgba: &[u8]) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 240 && p[1] < 15 && p[2] > 240)
        .count()
}

#[test]
fn a_moving_figure_is_removed_kept_whole_or_taken_from_the_chosen_frame() {
    let scene = Scene {
        over: walker,
        ..PLAIN
    };
    let input = frames(scene, 12);
    let alignment = align(&input, &[]).unwrap();
    let area = 36 * 80;
    let (_, _, cleaned) = compose(&input, &alignment, &Mode::Background);
    assert!(magenta(&cleaned) < area / 4, "{}", magenta(&cleaned));
    let (width, _, kept) = compose(&input, &alignment, &Mode::Keep(vec![4]));
    assert!(magenta(&kept) >= area, "{}", magenta(&kept));
    let at = (100 * width + 4 * 17 + 60 + 4 * 9 + 18) * 4;
    assert_eq!(&kept[at..at + 3], [255, 0, 255]);
    let (_, _, seamed) = compose(&input, &alignment, &Mode::Seam);
    assert!(magenta(&seamed) == 0 || magenta(&seamed) >= area * 3 / 4);
    let (_, _, plain) = compose(&input, &alignment, &Mode::Keep(vec![99]));
    assert_eq!(plain, cleaned);
}

#[test]
fn seams_take_every_pixel_from_a_single_frame() {
    let scene = Scene { noise: 6, ..PLAIN };
    let input = frames(scene, 3);
    let alignment = align(&input, &[]).unwrap();
    let (width, height, rgba) = compose(&input, &alignment, &Mode::Seam);
    for y in (0..height).step_by(7) {
        for x in (0..width).step_by(7) {
            let pixel = &rgba[(y * width + x) * 4..][..3];
            let original = input.iter().zip(&alignment.placements).any(|(frame, p)| {
                let u = x as i64 - p.x.round() as i64;
                (0..WIDTH as i64).contains(&u)
                    && &frame.rgb()[(y * WIDTH + u as usize) * 3..][..3] == pixel
            });
            assert!(original, "{x},{y}");
        }
    }
    let downward = Scene {
        path: |i| (0, i * 21),
        ..PLAIN
    };
    assert!(error_against_background(downward, 6, &Mode::Seam) < 1.0);
}

#[test]
fn a_cut_inside_the_range_is_reported_and_offered_as_two_segments() {
    let warm = |_: i64, x: i64, y: i64| {
        let [r, g, _] = background(x, y, 900);
        Some([200 + r / 8, g / 3, 20])
    };
    let mut input = frames(PLAIN, 1);
    let other = Scene {
        over: warm,
        ..PLAIN
    };
    input.extend((0..3).map(|i| {
        frame(
            Scene {
                over: warm,
                noise: 0,
                ..other
            },
            900,
            i,
        )
    }));
    let still = frame(other, 900, 0);
    let mut moving = still.rgb().to_vec();
    moving.rotate_left(300);
    input.push(Frame::new(WIDTH, HEIGHT, moving).unwrap());
    let alignment = align(&input, &[]).unwrap();
    assert!(!alignment.confident());
    assert!(
        alignment
            .issues
            .iter()
            .any(|i| i.reason == Reason::Cut && i.from == 9 && i.to == 10),
        "{:?}",
        alignment.issues
    );
    assert!(is_cut(&input[9], &input[10]) && !is_cut(&input[0], &input[1]));
    assert_eq!(segments(input.clone()), [0..10, 10..14]);
    assert!(segments(vec![input[0].clone(); 4]).is_empty());
}

fn resampled(index: i64, scale: f64, angle: f64, seed: u64) -> Frame {
    let (sin, cos) = (angle * index as f64).sin_cos();
    let zoom = 1.0 + scale * index as f64;
    let rgb = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let (u, v) = (x as f64 - 160.0, y as f64 - 100.0);
            let source_x = (cos * u - sin * v) / zoom + 160.0 + index as f64 * 6.0;
            let source_y = (sin * u + cos * v) / zoom + 100.0;
            background(source_x.round() as i64, source_y.round() as i64, seed)
        })
        .collect();
    Frame::new(WIDTH, HEIGHT, rgb).unwrap()
}

fn reasons(frames: &[Frame]) -> Vec<Reason> {
    let alignment = align(frames, &[]).unwrap();
    alignment.issues.iter().map(|i| i.reason).collect()
}

#[test]
fn zoom_rotation_fade_and_layered_scrolling_ask_for_a_manual_check() {
    let zoomed: Vec<Frame> = (0..6).map(|i| resampled(i, 0.03, 0.0, 2)).collect();
    let found = reasons(&zoomed);
    assert!(found.contains(&Reason::Zoom), "{found:?}");
    let turned: Vec<Frame> = (0..6).map(|i| resampled(i, 0.0, 0.025, 2)).collect();
    let found = reasons(&turned);
    assert!(found.contains(&Reason::Rotation), "{found:?}");
    let faded: Vec<Frame> = (0..6)
        .map(|i| {
            let clear = frame(PLAIN, 2, i);
            let rgb = clear
                .rgb()
                .iter()
                .map(|v| (u32::from(*v) * (10 - i as u32) / 10) as u8)
                .collect();
            Frame::new(WIDTH, HEIGHT, rgb).unwrap()
        })
        .collect();
    let found = reasons(&faded);
    assert!(found.contains(&Reason::Fade), "{found:?}");
    let layered: Vec<Frame> = (0..6)
        .map(|i| {
            let rgb = (0..HEIGHT as i64)
                .flat_map(|y| (0..WIDTH as i64).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    if y < 110 {
                        background(x + i * 5, y, 2)
                    } else {
                        background(x + i * 19, y, 3)
                    }
                })
                .collect();
            Frame::new(WIDTH, HEIGHT, rgb).unwrap()
        })
        .collect();
    let found = reasons(&layered);
    assert!(found.contains(&Reason::Layers), "{found:?}");
}

#[test]
fn a_pan_taller_than_a_texture_is_written_without_loss() {
    let scene = Scene {
        path: |i| (0, i * 200),
        size: (160, 360),
        ..PLAIN
    };
    let input: Vec<Frame> = (0..45).map(|i| frame(scene, 4, i)).collect();
    let alignment = align(&input, &[]).unwrap();
    assert!(alignment.confident(), "{:?}", alignment.issues);
    let canvas = Canvas::new(
        &input,
        &alignment.fixed,
        &alignment.placements,
        &Mode::Background,
    )
    .unwrap();
    assert_eq!(canvas.size(), (160, 9160));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("tall.png");
    let mut steps = Vec::new();
    canvas.write_png(&path, |done| steps.push(done)).unwrap();
    assert!(steps.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(steps.last(), Some(&1.0));
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!((info.width, info.height), (160, 9160));
    for y in (0..9160).step_by(97) {
        let pixel = &rgba[(y * 160 + 33) * 4..][..3];
        assert_eq!(pixel, background(33, y as i64, 4), "row {y}");
    }
    assert!(!directory.path().join("tall.png.part").exists());
    let missing = directory.path().join("no/such/folder.png");
    assert_eq!(canvas.write_png(&missing, |_| {}), Err(StitchError::Output));
}

#[test]
fn repeated_runs_give_the_same_picture() {
    let scene = Scene {
        over: walker,
        noise: 3,
        ..PLAIN
    };
    let input = frames(scene, 9);
    let first = align(&input, &[]).unwrap();
    assert_eq!(first, align(&input, &[]).unwrap());
    for mode in [Mode::Background, Mode::Seam, Mode::Keep(vec![0])] {
        assert_eq!(
            compose(&input, &first, &mode),
            compose(&input, &first, &mode)
        );
    }
}

#[test]
fn marked_areas_are_ignored_and_placements_can_be_corrected_by_hand() {
    let input = frames(PLAIN, 15);
    let mark = Area {
        x: 100,
        y: 50,
        width: 40,
        height: 30,
    };
    let alignment = align(&input, &[mark]).unwrap();
    assert!(alignment.fixed[60 * WIDTH + 120] && !alignment.fixed[60 * WIDTH + 20]);
    let mut placements = alignment.placements.clone();
    placements.retain(|p| p.frame != 9);
    placements[8].x += 40.0;
    let canvas = Canvas::new(&input, &alignment.fixed, &placements, &Mode::Background).unwrap();
    assert_eq!(canvas.size(), (WIDTH + 8 * 17 + 40, HEIGHT));
    let small = canvas.render((0, 0), (50, 20), 4);
    let whole = canvas.render((0, 0), (200, 80), 1);
    assert_eq!(
        &small[(50 * 3 + 7) * 4..][..4],
        &whole[(200 * 12 + 28) * 4..][..4]
    );
    let beyond = canvas.render((10_000, 0), (2, 2), 1);
    assert_eq!(beyond, [0; 16]);
}

#[test]
fn input_that_cannot_be_stitched_is_refused() {
    let still = Scene {
        path: |_| (0, 0),
        ..PLAIN
    };
    assert_eq!(align(&frames(still, 1), &[]), Err(StitchError::NoMotion));
    assert_eq!(align(&[], &[]), Err(StitchError::NoMotion));
    for (width, height, length) in [(31, 32, 2976), (32, 31, 2976), (32, 32, 3071)] {
        assert_eq!(
            Frame::new(width, height, vec![0; length]),
            Err(StitchError::InvalidFrame)
        );
    }
    let small = Frame::new(32, 32, vec![0; 3072]).unwrap();
    let wide = Frame::new(33, 32, vec![0; 3168]).unwrap();
    assert_eq!(
        align(&[small.clone(), wide], &[]),
        Err(StitchError::SizeMismatch)
    );
    let frames = [small];
    let fixed = vec![false; 1024];
    let place = |frame, x| Placement { frame, x, y: 0.0 };
    for placements in [
        vec![],
        vec![place(1, 0.0)],
        vec![place(0, f64::NAN)],
        vec![place(0, 0.0), place(0, 1e9)],
    ] {
        let canvas = Canvas::new(&frames, &fixed, &placements, &Mode::Background);
        assert_eq!(canvas.err(), Some(StitchError::NothingPlaced));
    }
}
