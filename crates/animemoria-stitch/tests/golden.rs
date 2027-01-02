use animemoria_stitch::{Alignment, Canvas, Frame, Mode, Placement, StitchError, align};

const WIDTH: usize = 320;
const HEIGHT: usize = 200;
const COUNT: i64 = 10;
const LEAST: (f64, f64) = (29.0, 29.0);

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

fn compose(frames: &[Frame], alignment: &Alignment, mode: Mode) -> (usize, usize, Vec<u8>) {
    let canvas = Canvas::new(frames, &alignment.fixed, &alignment.placements, &mode).unwrap();
    let (width, height) = canvas.size();
    (width, height, canvas.render((0, 0), (width, height), 1))
}

fn error_against_background(scene: Scene, seed: u64, mode: Mode) -> f64 {
    let input = frames(scene, seed);
    let alignment = align(&input).unwrap();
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
    let paths: [Path; 5] = [
        |i| (-i * 31, 0),
        |i| (0, -i * 23),
        |i| (i * 16, i * 9),
        |i| (-i * 12, i * 18),
        |i| (i * i, i * i),
    ];
    for (index, path) in paths.into_iter().enumerate() {
        let scene = Scene {
            path,
            size: (256, 160),
            ..PLAIN
        };
        let error = error_against_background(scene, index as u64 * 1000 + 5, Mode::Background);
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
    let error = error_against_background(overlaid, 41, Mode::Background);
    assert!(error < 4.0, "{error}");
    let input = frames(overlaid, 41);
    let fixed = align(&input).unwrap().fixed;
    let still = |x: usize, y: usize| fixed[y * overlaid.size.0 + x];
    assert!(still(237, 20) && still(302, 20) && still(260, 11) && still(260, 40));
    let large = Scene {
        path: |i| (i * 53, i * 7),
        size: (672, 378),
        noise: 3,
        ..PLAIN
    };
    let error = error_against_background(large, 8, Mode::Background);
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
fn a_moving_figure_is_removed_by_the_background_and_never_halved_by_seams() {
    let scene = Scene {
        over: walker,
        ..PLAIN
    };
    let input = frames(scene, 12);
    let alignment = align(&input).unwrap();
    let area = 36 * 80;
    let (_, _, cleaned) = compose(&input, &alignment, Mode::Background);
    assert!(magenta(&cleaned) < area / 4, "{}", magenta(&cleaned));
    let (_, _, seamed) = compose(&input, &alignment, Mode::Seam);
    assert!(magenta(&seamed) == 0 || magenta(&seamed) >= area * 3 / 4);
}

#[test]
fn seams_keep_the_frames_own_pixels_away_from_the_joins() {
    let scene = Scene { noise: 6, ..PLAIN };
    let input = frames(scene, 3);
    let alignment = align(&input).unwrap();
    let (width, height, rgba) = compose(&input, &alignment, Mode::Seam);
    let (mut kept, mut checked) = (0, 0);
    for y in (0..height).step_by(7) {
        for x in (0..width).step_by(7) {
            let pixel = &rgba[(y * width + x) * 4..][..3];
            let original = input.iter().zip(&alignment.placements).any(|(frame, p)| {
                let u = x as i64 - p.x.round() as i64;
                (0..WIDTH as i64).contains(&u)
                    && &frame.rgb()[(y * WIDTH + u as usize) * 3..][..3] == pixel
            });
            kept += usize::from(original);
            checked += 1;
        }
    }
    assert!(kept * 10 >= checked * 9, "{kept} of {checked}");
    assert!(kept < checked, "the joins are blended");
    let downward = Scene {
        path: |i| (0, i * 21),
        ..PLAIN
    };
    assert!(error_against_background(downward, 6, Mode::Seam) < 1.0);
}

#[test]
fn unrelated_frames_after_a_pan_do_not_move_the_frames_before_them() {
    let warm = |_: i64, x: i64, y: i64| {
        let [r, g, _] = background(x, y, 900);
        Some([200 + r / 8, g / 3, 20])
    };
    let other = Scene {
        over: warm,
        ..PLAIN
    };
    let mut input = frames(PLAIN, 1);
    let still = frame(other, 900, 0);
    let mut moving = still.rgb().to_vec();
    moving.rotate_left(300);
    input.push(still);
    input.push(Frame::new(WIDTH, HEIGHT, moving).unwrap());
    let placements = align(&input).unwrap().placements;
    for (index, placement) in placements.iter().take(COUNT as usize).enumerate() {
        let expected = (index * 17) as f64;
        assert!((placement.x - expected).abs() < 1.0, "{placement:?}");
        assert!(placement.y.abs() < 1.0, "{placement:?}");
    }
}

#[test]
fn a_still_picture_that_only_fades_has_no_motion() {
    let faded: Vec<Frame> = (0..6)
        .map(|i| {
            let clear = frame(PLAIN, 2, 0);
            let rgb = clear
                .rgb()
                .iter()
                .map(|v| (u32::from(*v) * (10 - i) / 10) as u8)
                .collect();
            Frame::new(WIDTH, HEIGHT, rgb).unwrap()
        })
        .collect();
    assert_eq!(align(&faded), Err(StitchError::NoMotion));
}

#[test]
fn a_pan_taller_than_a_texture_is_written_without_loss() {
    let scene = Scene {
        path: |i| (0, i * 260),
        size: (128, 400),
        ..PLAIN
    };
    let input: Vec<Frame> = (0..32).map(|i| frame(scene, 4, i)).collect();
    let alignment = align(&input).unwrap();
    let canvas = Canvas::new(
        &input,
        &alignment.fixed,
        &alignment.placements,
        &Mode::Background,
    )
    .unwrap();
    assert_eq!(canvas.size(), (128, 8460));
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
    assert_eq!((info.width, info.height), (128, 8460));
    for y in (0..8460).step_by(97) {
        let pixel = &rgba[(y * 128 + 33) * 4..][..3];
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
        size: (256, 160),
        ..PLAIN
    };
    let input = frames(scene, 9);
    let first = align(&input).unwrap();
    assert_eq!(first, align(&input).unwrap());
    for mode in [Mode::Background, Mode::Seam] {
        assert_eq!(compose(&input, &first, mode), compose(&input, &first, mode));
    }
}

#[test]
fn the_canvas_covers_the_given_placements_and_renders_at_any_step() {
    let input = frames(PLAIN, 15);
    let alignment = align(&input).unwrap();
    let mut placements = alignment.placements.clone();
    placements.retain(|p| p.frame != 9);
    placements[8].x += 40.0;
    let canvas = Canvas::new(&input, &alignment.fixed, &placements, &Mode::Background).unwrap();
    assert_eq!(canvas.size(), (WIDTH + 8 * 17 + 40, HEIGHT));
    let small = canvas.render((0, 0), (50, 20), 4);
    let whole = canvas.render((0, 0), (200, 80), 1);
    for channel in 0..3 {
        let total: u32 = (12..16)
            .flat_map(|y| (28..32).map(move |x| (y * 200 + x) * 4 + channel))
            .map(|at| u32::from(whole[at]))
            .sum();
        let shown = small[(50 * 3 + 7) * 4 + channel];
        assert_eq!(u32::from(shown), (total + 8) / 16);
    }
    let beyond = canvas.render((10_000, 0), (2, 2), 1);
    assert_eq!(beyond, [0; 16]);
}

#[test]
fn input_that_cannot_be_stitched_is_refused() {
    let still = Scene {
        path: |_| (0, 0),
        ..PLAIN
    };
    assert_eq!(align(&frames(still, 1)), Err(StitchError::NoMotion));
    assert_eq!(align(&[]), Err(StitchError::NoMotion));
    for (width, height, length) in [(31, 32, 2976), (32, 31, 2976), (32, 32, 3071)] {
        assert_eq!(
            Frame::new(width, height, vec![0; length]),
            Err(StitchError::InvalidFrame)
        );
    }
    let small = Frame::new(32, 32, vec![0; 3072]).unwrap();
    let wide = Frame::new(33, 32, vec![0; 3168]).unwrap();
    assert_eq!(
        align(&[small.clone(), wide]),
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

fn drawing(x: f64, y: f64) -> [f64; 3] {
    let line = |a: f64, b: f64, spacing: f64, half: f64| {
        let t = (a * x + b * y) / a.hypot(b);
        let away = (t - (t / spacing).round() * spacing).abs();
        (0.5 + half - away).clamp(0.0, 1.0)
    };
    let ring = |cx: f64, cy: f64, radius: f64| {
        let away = ((x - cx).hypot(y - cy) - radius).abs();
        (1.3 - away).clamp(0.0, 1.0)
    };
    let ink = (0..24).fold(
        line(1.0, 3.1, 97.0, 0.7).max(line(2.3, -1.0, 131.0, 0.6)),
        |ink, i| {
            let k = f64::from(i);
            let centre = ((k * 311.0) % 580.0 + 30.0, (k * 173.0) % 500.0 + 20.0);
            ink.max(ring(centre.0, centre.1, 12.0 + (k * 7.0) % 30.0))
        },
    );
    let pen = [40.0, 30.0, 36.0];
    let paper = [228.0, 200.0, 182.0];
    std::array::from_fn(|c| paper[c] * (1.0 - ink) + pen[c] * ink)
}

#[test]
fn thin_slanted_lines_stay_smooth_when_the_pan_moves_by_fractions_of_a_pixel() {
    const STEP: f64 = 4.3;
    let (width, height) = (640, 360);
    let input: Vec<Frame> = (0..8)
        .map(|i| {
            let down = STEP * f64::from(i);
            let rgb = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| drawing(x as f64, y as f64 + down))
                .map(|v| v.round() as u8)
                .collect();
            Frame::new(width, height, rgb).unwrap()
        })
        .collect();
    let alignment = align(&input).unwrap();
    for placement in &alignment.placements {
        let truth = STEP * placement.frame as f64;
        assert!((placement.y - truth).abs() < 0.3, "{placement:?}");
        assert!(placement.x.abs() < 0.3, "{placement:?}");
    }
    for (mode, least) in [(Mode::Background, LEAST.0), (Mode::Seam, LEAST.1)] {
        let (across, down, rgba) = compose(&input, &alignment, mode);
        let (mut error, mut count) = (0.0, 0.0);
        for y in 4..down - 4 {
            for x in 4..across - 4 {
                let truth = drawing(x as f64, y as f64);
                if truth[0] < 200.0 {
                    for (channel, value) in truth.iter().enumerate() {
                        error += (f64::from(rgba[(y * across + x) * 4 + channel]) - value).powi(2);
                        count += 1.0;
                    }
                }
            }
        }
        let psnr = 10.0 * (255.0_f64.powi(2) * count / error).log10();
        println!("{mode:?} {psnr:.2}");
        assert!(psnr > least, "{mode:?}: {psnr}");
    }
}

const SWING: [i64; 8] = [0, 14, 24, 14, 0, -14, -24, -14];
const FIGURES: [i64; 2] = [230, 400];
const FRAMES: i64 = 24;
const ADVANCE: i64 = 12;

fn swaying(phase: i64, world: i64, y: i64) -> Option<[u8; 3]> {
    FIGURES.iter().find_map(|&centre| {
        let swing = SWING[phase.rem_euclid(8) as usize];
        let lean = swing * (150 - y).max(0) / 200;
        let head = (world - centre - lean).pow(2) + (y - 55).pow(2) < 20 * 20;
        let body = (world - centre - lean).abs() < 22 && (75..170).contains(&y);
        let arm = (world - centre - swing).abs() < 34 && (95..108).contains(&y);
        let stripe = ((world - centre - lean).div_euclid(9) + y.div_euclid(11)) % 2 == 0;
        if arm {
            Some([250, 214, 190])
        } else if head {
            Some([30, 20, 60])
        } else {
            body.then_some(if stripe { [200, 40, 70] } else { [120, 20, 50] })
        }
    })
}

fn animated(seed: u64, offset: i64, index: i64) -> Vec<Frame> {
    (0..FRAMES)
        .map(|frame| {
            let rgb = (0..HEIGHT as i64)
                .flat_map(|y| (0..WIDTH as i64).map(move |x| (x + frame * ADVANCE, y)))
                .flat_map(|(world, y)| {
                    swaying(frame + offset + index, world, y)
                        .unwrap_or_else(|| background(world, y, seed))
                })
                .collect();
            Frame::new(WIDTH, HEIGHT, rgb).unwrap()
        })
        .collect()
}

fn torn(rgba: &[u8], width: usize, seed: u64, centre: i64) -> usize {
    (0..8)
        .map(|phase| {
            (20..180)
                .flat_map(|y| (centre - 60..centre + 60).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let truth = swaying(phase, x, y).unwrap_or_else(|| background(x, y, seed));
                    let shown = &rgba[(y as usize * width + x as usize) * 4..][..3];
                    (0..3).any(|c| shown[c].abs_diff(truth[c]) > 40)
                })
                .count()
        })
        .min()
        .unwrap()
}

#[test]
fn a_figure_swaying_during_a_pan_is_neither_torn_nor_doubled() {
    let mut total = 0;
    for (seed, offset) in [(5, 0), (21, 3), (77, 5), (130, 6)] {
        let input = animated(seed, offset, 0);
        let alignment = align(&input).unwrap();
        let (width, _, rgba) = compose(&input, &alignment, Mode::Seam);
        let each = FIGURES.map(|centre| torn(&rgba, width, seed, centre));
        println!("seed {seed} torn {each:?}");
        total += each.iter().sum::<usize>();
    }
    println!("torn total {total}");
    assert!(total < 100, "{total}");
}
