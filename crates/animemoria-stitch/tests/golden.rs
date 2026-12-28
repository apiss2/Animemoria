use animemoria_stitch::{Frame, Panorama, StitchError, stitch};

const WIDTH: usize = 160;
const HEIGHT: usize = 96;

fn hash(x: i64, y: i64, seed: u64) -> u64 {
    let mut value = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(seed);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^ (value >> 31)
}

fn background(x: i64, y: i64, seed: u64) -> u8 {
    let cell = |u: i64, v: i64, salt: u64| hash(u, v, seed.wrapping_add(salt));
    let blob = |size: i64, salt: u64| {
        let row = y.div_euclid(size);
        let skew = (cell(row, 0, salt + 1) % size as u64) as i64;
        let column = (x + skew).div_euclid(size);
        let lift = (cell(column, 1, salt + 2) % size as u64) as i64;
        cell(column, (y + lift).div_euclid(size), salt)
    };
    (blob(11, 10) % 180 + blob(3, 20) % 60) as u8
}

#[derive(Clone, Copy)]
struct Material {
    path: fn(i64) -> (i64, i64),
    logo: bool,
    noise: u64,
    holds: usize,
}

const PLAIN: Material = Material {
    path: |i| (i * 9, 0),
    logo: false,
    noise: 0,
    holds: 1,
};

fn frames(material: Material, seed: u64) -> Vec<Frame> {
    (0..10)
        .flat_map(|index| {
            let (offset_x, offset_y) = (material.path)(index);
            let luma = (0..HEIGHT as i64)
                .flat_map(|y| (0..WIDTH as i64).map(move |x| (x, y)))
                .map(|(x, y)| {
                    if material.logo && (120..150).contains(&x) && (8..24).contains(&y) {
                        return if (x / 3 + y / 3) % 2 == 0 { 250 } else { 5 };
                    }
                    let noise = hash(x, y, index as u64 + 99) % (material.noise + 1);
                    background(x + offset_x, y + offset_y, seed).saturating_add(noise as u8)
                })
                .collect();
            std::iter::repeat_n(Frame::new(WIDTH, HEIGHT, luma).unwrap(), material.holds)
        })
        .collect()
}

fn error(panorama: &Panorama, material: Material, seed: u64) -> f64 {
    let offsets: Vec<_> = (0..10).map(material.path).collect();
    let left = offsets.iter().map(|o| o.0).min().unwrap();
    let top = offsets.iter().map(|o| o.1).min().unwrap();
    let width = offsets.iter().map(|o| o.0).max().unwrap() - left + WIDTH as i64;
    let height = offsets.iter().map(|o| o.1).max().unwrap() - top + HEIGHT as i64;
    if (panorama.width as i64, panorama.height as i64) != (width, height) {
        return f64::INFINITY;
    }
    let mut total = 0.0;
    let mut count = 0.0;
    for (at, value) in panorama.luma.iter().enumerate() {
        if !panorama.covered[at] {
            continue;
        }
        let x = (at % panorama.width) as i64 + left;
        let y = (at / panorama.width) as i64 + top;
        total += f64::from(value.abs_diff(background(x, y, seed)));
        count += 1.0;
    }
    total / count
}

fn materials() -> Vec<Material> {
    let pan = |path| Material { path, ..PLAIN };
    let paths: [fn(i64) -> (i64, i64); 10] = [
        |i| (i * 9, 0),
        |i| (-i * 13, 0),
        |i| (0, i * 7),
        |i| (0, -i * 11),
        |i| (i * 8, i * 5),
        |i| (-i * 6, i * 9),
        |i| (i * i, 0),
        |i| (0, i * i),
        |i| (i * 21, i * 2),
        |i| (i * 3, -i * 3),
    ];
    let mut all: Vec<_> = paths.into_iter().map(pan).collect();
    all.extend(paths.into_iter().take(4).map(|path| Material {
        logo: true,
        ..pan(path)
    }));
    all.extend(paths.into_iter().take(3).map(|path| Material {
        noise: 4,
        ..pan(path)
    }));
    all.extend(paths.into_iter().skip(4).take(3).map(|path| Material {
        logo: true,
        noise: 3,
        holds: 3,
        ..pan(path)
    }));
    all
}

#[test]
fn every_synthetic_pan_is_reconstructed() {
    let failures: Vec<_> = materials()
        .into_iter()
        .enumerate()
        .filter_map(|(index, material)| {
            let seed = index as u64 * 1000 + 5;
            match stitch(&frames(material, seed)) {
                Ok(panorama) => {
                    let error = error(&panorama, material, seed);
                    (error > 4.0).then(|| format!("{index}: mean error {error}"))
                }
                Err(failure) => Some(format!("{index}: {failure}")),
            }
        })
        .collect();
    assert_eq!(materials().len(), 20);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn result_does_not_depend_on_repeated_runs() {
    let input = frames(PLAIN, 3);
    assert_eq!(stitch(&input), stitch(&input));
}

#[test]
fn still_scene_is_not_a_pan() {
    let still = Material {
        path: |_| (0, 0),
        ..PLAIN
    };
    assert_eq!(stitch(&frames(still, 1)), Err(StitchError::NoMotion));
    assert_eq!(stitch(&[]), Err(StitchError::NoMotion));
}

#[test]
fn unrelated_frames_are_rejected() {
    let cut = [frames(PLAIN, 1).remove(0), frames(PLAIN, 777).remove(0)];
    let outcome = stitch(&cut).map(|p| (p.width, p.height));
    assert!(
        matches!(outcome, Err(StitchError::LowConfidence(_))),
        "{outcome:?}"
    );
}

#[test]
fn malformed_frames_are_rejected() {
    for (width, height, length) in [(7, 8, 56), (8, 7, 56), (8, 8, 63)] {
        assert_eq!(
            Frame::new(width, height, vec![0; length]),
            Err(StitchError::InvalidFrame)
        );
    }
    for (width, height) in [(9, 8), (8, 9)] {
        let mixed = [
            Frame::new(8, 8, vec![0; 64]).unwrap(),
            Frame::new(width, height, vec![0; 72]).unwrap(),
        ];
        assert_eq!(stitch(&mixed), Err(StitchError::SizeMismatch));
    }
}
