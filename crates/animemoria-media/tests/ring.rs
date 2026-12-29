use std::time::Duration;

use animemoria_media::{FragmentRing, RingError};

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

fn saved(ring: &FragmentRing) -> Vec<u8> {
    let mut bytes = Vec::new();
    ring.write_to(&mut bytes).unwrap();
    bytes
}

fn ring_with(retain: u64, seconds: impl IntoIterator<Item = u64>) -> FragmentRing {
    let mut ring = FragmentRing::new(Duration::from_secs(retain));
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
    let mut ring = FragmentRing::new(Duration::from_secs(15));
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
    let push = |bytes: &[u8]| FragmentRing::new(Duration::from_secs(1)).push(bytes);
    assert_eq!(push(&words(&[4, 0])), Err(RingError::MalformedBox));
    assert_eq!(push(&fragment(0)), Err(RingError::NoVideoTrack));
    let audio_only = boxed("moov", &track(2, "soun", 48_000));
    assert_eq!(push(&audio_only), Err(RingError::NoVideoTrack));
    let stray = [init(), boxed("mdat", b"x")].concat();
    assert_eq!(push(&stray), Err(RingError::MalformedBox));
    let untimed = [init(), boxed("moof", &traf(2, 0))].concat();
    assert_eq!(push(&untimed), Err(RingError::NoTimestamp));
}

#[test]
fn rejects_unusable_movie_headers_and_overrunning_children() {
    let push = |bytes: &[u8]| FragmentRing::new(Duration::from_secs(1)).push(bytes);
    let stopped_clock = boxed("moov", &track(1, "vide", 0));
    assert_eq!(push(&stopped_clock), Err(RingError::MalformedBox));
    let overrun = boxed("moov", &words(&[100, 0]));
    assert_eq!(push(&overrun), Err(RingError::MalformedBox));
    let other_boxes = boxed("moov", &boxed("mvhd", &words(&[0])));
    assert_eq!(push(&other_boxes), Err(RingError::NoVideoTrack));
}
