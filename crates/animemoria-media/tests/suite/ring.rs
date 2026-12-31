use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;
use std::time::Duration;

use animemoria_media::{ClipInfo, FragmentRing, RingError};

fn boxed(name: &str, body: &[u8]) -> Vec<u8> {
    let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(name.as_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn track(id: u32, handler: &str, timescale: u32) -> Vec<u8> {
    let header = boxed("tkhd", &words(&[0, 0, 0, id]));
    let media_header = boxed("mdhd", &words(&[0, 0, 0, timescale]));
    let mut kind = words(&[0, 0]);
    kind.extend_from_slice(handler.as_bytes());
    let media = boxed("mdia", &[media_header, boxed("hdlr", &kind)].concat());
    boxed("trak", &[header, media].concat())
}

fn init() -> Vec<u8> {
    let movie = [track(2, "soun", 48_000), track(1, "vide", 1_000)].concat();
    [boxed("ftyp", b"isom"), boxed("moov", &movie)].concat()
}

fn traf(track_id: u32, time: u64) -> Vec<u8> {
    let header = boxed("tfhd", &words(&[0, track_id]));
    let mut decode = words(&[0x0100_0000]);
    decode.extend(time.to_be_bytes());
    boxed("traf", &[header, boxed("tfdt", &decode)].concat())
}

fn fragment(second: u64) -> Vec<u8> {
    let moof = [traf(2, 0), traf(1, second * 1_000)].concat();
    [boxed("moof", &moof), boxed("mdat", &[second as u8; 3])].concat()
}

type Clips = Vec<(ClipInfo, Vec<u8>)>;

fn range(ring: &FragmentRing, start: u64, end: u64) -> Clips {
    let shared = Rc::new(RefCell::new(Clips::new()));
    ring.write_range(seconds(start), seconds(end), sink(&shared))
        .unwrap();
    shared.take()
}

fn tail(ring: &FragmentRing, length: u64) -> Clips {
    let shared = Rc::new(RefCell::new(Clips::new()));
    ring.write_tail(seconds(length), sink(&shared)).unwrap();
    shared.take()
}

struct Sink(Rc<RefCell<Clips>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().last_mut().unwrap().1.extend(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn sink(shared: &Rc<RefCell<Clips>>) -> impl FnMut(ClipInfo) -> io::Result<Sink> {
    let shared = shared.clone();
    move |info| {
        shared.borrow_mut().push((info, Vec::new()));
        Ok(Sink(shared.clone()))
    }
}

fn seconds(value: u64) -> Duration {
    Duration::from_secs(value)
}

fn saved(ring: &FragmentRing) -> Vec<u8> {
    range(ring, 0, 1_000_000)
        .into_iter()
        .flat_map(|(_, bytes)| bytes)
        .collect()
}

fn parts(values: impl IntoIterator<Item = u64>) -> Vec<u8> {
    let fragments: Vec<u8> = values.into_iter().flat_map(fragment).collect();
    [init(), fragments].concat()
}

fn ring_with(retain: u64, seconds: impl IntoIterator<Item = u64>) -> FragmentRing {
    let mut ring = FragmentRing::new(Duration::from_secs(retain), 1 << 20);
    ring.push(&init()).unwrap();
    for second in seconds {
        ring.push(&fragment(second)).unwrap();
    }
    ring
}

#[test]
fn saves_header_followed_by_fragments() {
    let ring = ring_with(15, 0..3);
    let expected = [init(), fragment(0), fragment(1), fragment(2)].concat();
    assert_eq!(saved(&ring), expected);
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.byte_len(), expected.len() - init().len());
}

#[test]
fn keeps_at_least_the_retention_before_the_newest_fragment() {
    let ring = ring_with(15, 0..40);
    assert_eq!(ring.len(), 16);
    let kept: Vec<u8> = (24..40).flat_map(fragment).collect();
    assert_eq!(saved(&ring), [init(), kept].concat());
}

#[test]
fn keeps_a_fragment_that_still_covers_the_retention_boundary() {
    let ring = ring_with(5, [0, 4, 8]);
    assert_eq!(ring.len(), 3);
    let ring = ring_with(4, [0, 4, 8]);
    assert_eq!(ring.len(), 2);
}

#[test]
fn accepts_input_split_at_any_byte() {
    let stream = [init(), fragment(0), fragment(1), boxed("mfra", b"")].concat();
    let mut ring = FragmentRing::new(seconds(15), 1 << 20);
    for byte in &stream {
        ring.push(std::slice::from_ref(byte)).unwrap();
    }
    assert_eq!(saved(&ring), [init(), fragment(0), fragment(1)].concat());
}

#[test]
fn drops_an_unfinished_fragment() {
    let mut ring = ring_with(15, [0]);
    let next = fragment(1);
    ring.push(&next[..next.len() - 1]).unwrap();
    assert_eq!(saved(&ring), [init(), fragment(0)].concat());
    assert!(!ring.is_empty());
}

#[test]
fn rejects_broken_streams() {
    let push = |bytes: &[u8]| FragmentRing::new(seconds(1), 1 << 20).push(bytes);
    assert_eq!(push(&words(&[4, 0])), Err(RingError::MalformedBox));
    assert_eq!(push(&fragment(0)), Err(RingError::NoVideoTrack));
    assert_eq!(
        push(&[boxed("ftyp", b"isom"), fragment(0)].concat()),
        Err(RingError::NoVideoTrack)
    );
    let audio_only = boxed("moov", &track(2, "soun", 48_000));
    assert_eq!(push(&audio_only), Err(RingError::NoVideoTrack));
    let stray = [init(), boxed("mdat", b"x")].concat();
    assert_eq!(push(&stray), Err(RingError::MalformedBox));
    let untimed = [init(), boxed("moof", &traf(2, 0))].concat();
    assert_eq!(push(&untimed), Err(RingError::NoTimestamp));
}

#[test]
fn rejects_unusable_movie_headers_and_overrunning_children() {
    let push = |bytes: &[u8]| {
        let stream = [boxed("ftyp", b"isom"), bytes.to_vec()].concat();
        FragmentRing::new(seconds(1), 1 << 20).push(&stream)
    };
    let stopped_clock = boxed("moov", &track(1, "vide", 0));
    assert_eq!(push(&stopped_clock), Err(RingError::MalformedBox));
    let overrun = boxed("moov", &words(&[100, 0]));
    assert_eq!(push(&overrun), Err(RingError::MalformedBox));
    let other_boxes = boxed("moov", &boxed("mvhd", &words(&[0])));
    assert_eq!(push(&other_boxes), Err(RingError::NoVideoTrack));
}

#[test]
fn cuts_the_fragments_that_overlap_a_range() {
    let ring = ring_with(60, 0..10);
    let clips = range(&ring, 3, 6);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].0.start, seconds(3));
    assert_eq!(clips[0].1, parts(3..6));
}

#[test]
fn includes_the_fragment_that_contains_the_range_start() {
    let ring = ring_with(60, [0, 4, 8]);
    assert_eq!(range(&ring, 5, 6)[0].1, parts([4]));
    assert_eq!(range(&ring, 4, 9)[0].1, parts([4, 8]));
    assert_eq!(range(&ring, 100, 200)[0].1, parts([8]));
}

#[test]
fn writes_nothing_for_an_empty_selection() {
    assert!(range(&ring_with(60, 2..4), 0, 2).is_empty());
    assert!(range(&ring_with(60, []), 0, 9).is_empty());
    assert!(tail(&ring_with(60, []), 5).is_empty());
}

#[test]
fn cuts_the_tail() {
    let ring = ring_with(60, 0..10);
    assert_eq!(tail(&ring, 3)[0].1, parts(6..10));
    assert_eq!(tail(&ring, 100)[0].1, parts(0..10));
    assert_eq!(ring.newest_start(), Some(seconds(9)));
}

#[test]
fn a_new_header_starts_a_segment_on_the_shared_timeline() {
    let mut ring = FragmentRing::new(seconds(60), 1 << 20);
    ring.begin_segment(Duration::ZERO, 640, 360);
    ring.push(&[init(), fragment(0), fragment(1)].concat())
        .unwrap();
    let unfinished = fragment(2);
    ring.push(&unfinished[..10]).unwrap();
    ring.begin_segment(seconds(5), 800, 600);
    ring.push(&[init(), fragment(0)].concat()).unwrap();
    let clips = range(&ring, 0, 100);
    let info: Vec<_> = clips
        .iter()
        .map(|(c, _)| (c.start.as_secs(), c.width, c.height))
        .collect();
    assert_eq!(info, [(0, 640, 360), (5, 800, 600)]);
    assert_eq!(clips[0].1, parts([0, 1]));
    assert_eq!(clips[1].1, parts([0]));
    assert_eq!(range(&ring, 3, 4).len(), 1);
}

#[test]
fn retention_drops_a_whole_old_segment() {
    let mut ring = ring_with(5, 0..3);
    ring.begin_segment(seconds(20), 2, 2);
    ring.push(&[init(), fragment(0), fragment(5)].concat())
        .unwrap();
    assert_eq!(range(&ring, 0, 100).len(), 1);
    assert_eq!(ring.len(), 2);
}

#[test]
fn never_holds_more_than_the_byte_limit() {
    let size = fragment(0).len();
    let mut ring = FragmentRing::new(seconds(60), size * 3);
    ring.push(&init()).unwrap();
    for second in 0..10 {
        ring.push(&fragment(second)).unwrap();
        assert!(ring.byte_len() <= size * 3);
    }
    assert_eq!(saved(&ring), parts(7..10));
}

#[test]
fn rejects_a_box_larger_than_the_limit() {
    let mut ring = FragmentRing::new(seconds(60), 16);
    assert_eq!(ring.push(&words(&[1_000, 0])), Err(RingError::BoxTooLarge));
}

fn timed_fragment(second: u64, header: &[u32], run: &[u32]) -> Vec<u8> {
    let mut decode = words(&[0x0100_0000]);
    decode.extend((second * 1_000).to_be_bytes());
    let boxes = [
        boxed("tfhd", &words(header)),
        boxed("tfdt", &decode),
        boxed("trun", &words(run)),
    ]
    .concat();
    let moof = boxed("traf", &boxes);
    [boxed("moof", &moof), boxed("mdat", b"x")].concat()
}

fn covered(header: &[u32], run: &[u32]) -> Result<Option<Duration>, RingError> {
    let mut ring = FragmentRing::new(seconds(60), 1 << 20);
    ring.push(&[init(), timed_fragment(1, header, run)].concat())?;
    Ok(ring.covered_until())
}

#[test]
fn knows_how_far_the_fragments_reach() {
    let millis = |value| Ok(Some(Duration::from_millis(value)));
    assert_eq!(covered(&[0, 1], &[0x100, 2, 300, 200]), millis(1_500));
    let all = [0xF05, 2, 0, 0, 300, 9, 9, 9, 200, 9, 9, 9];
    assert_eq!(covered(&[0, 1], &all), millis(1_500));
    assert_eq!(covered(&[0x0B, 1, 0, 0, 0, 100], &[0, 4]), millis(1_400));
    assert_eq!(covered(&[0x08, 1, 100], &[0, 2]), millis(1_200));
    assert_eq!(
        covered(&[0, 1], &[0x100, 3, 300]),
        Err(RingError::MalformedBox)
    );
    assert_eq!(FragmentRing::new(seconds(1), 64).covered_until(), None);
}

#[test]
fn reads_a_box_that_states_its_length_in_64_bits() {
    let mut large = words(&[1]);
    large.extend_from_slice(b"free");
    large.extend(19_u64.to_be_bytes());
    large.extend_from_slice(b"abc");
    let mut ring = ring_with(15, [0]);
    let stream = [large, fragment(1)].concat();
    for byte in &stream {
        ring.push(std::slice::from_ref(byte)).unwrap();
    }
    assert_eq!(saved(&ring), [init(), fragment(0), fragment(1)].concat());
}
