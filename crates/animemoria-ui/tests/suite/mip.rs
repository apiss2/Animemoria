use animemoria_ui::Level;

#[test]
fn every_level_halves_the_one_above_down_to_a_single_pixel() {
    let rgba: Vec<u8> = (0..5 * 3 * 4).map(|_| 200).collect();
    let levels = Level::below(&rgba, (5, 3));
    let sizes: Vec<_> = levels.iter().map(|level| level.size).collect();
    assert_eq!(sizes, [(2, 1), (1, 1)]);
    assert!(levels.iter().all(|l| l.rgba.iter().all(|v| *v == 200)));
    assert_eq!(levels[0].rgba.len(), 8);
    assert!(Level::below(&[1, 2, 3, 4], (1, 1)).is_empty());
}

#[test]
fn a_level_averages_two_by_two_pixels_and_repeats_a_lone_edge() {
    let checker = [[0, 0, 0, 255], [255, 255, 255, 255]];
    let rgba: Vec<u8> = (0..4)
        .flat_map(|y| (0..4).flat_map(move |x| checker[(x + y) % 2]))
        .collect();
    let levels = Level::below(&rgba, (4, 4));
    assert_eq!(levels.len(), 2);
    assert!(levels[0].rgba.chunks(4).all(|p| p == [128, 128, 128, 255]));
    let column = [
        10, 10, 10, 255, 30, 30, 30, 255, 90, 90, 90, 255, 91, 91, 91, 255,
    ];
    let levels = Level::below(&column, (1, 4));
    assert_eq!(levels[0].size, (1, 2));
    assert_eq!(levels[0].rgba, [20, 20, 20, 255, 91, 91, 91, 255]);
}
