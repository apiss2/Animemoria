use std::thread;
use std::time::Duration;

use animemoria_capture::{
    CaptureEvent, EventSink, FrameLimiter, LayoutError, Plane, SizeTracker, interleave, pack_rows,
};

fn packed(bytes: &[u8], row: usize, height: usize, stride: usize) -> Result<Vec<u8>, LayoutError> {
    let mut packed = Vec::new();
    let plane = Plane {
        bytes,
        row,
        height,
        stride,
    };
    pack_rows(&mut packed, plane)?;
    Ok(packed)
}

#[test]
fn padding_is_removed_from_every_row() {
    let slice = [1, 2, 3, 4, 9, 9, 5, 6, 7, 8, 9, 9];
    assert_eq!(packed(&slice, 4, 2, 6).unwrap(), [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(packed(&slice[..8], 4, 2, 4).unwrap(), slice[..8]);
}

#[test]
fn inconsistent_planes_are_rejected() {
    for (length, row, height, stride) in [
        (8, 8, 1, 4),
        (7, 4, 2, 4),
        (8, 0, 2, 4),
        (8, 4, 0, 4),
        (8, 4, usize::MAX, 4),
    ] {
        let result = packed(&vec![0; length], row, height, stride);
        assert_eq!(result, Err(LayoutError::Plane), "{length} {row} {height}");
    }
}

#[test]
fn planar_channels_are_interleaved_sample_by_sample() {
    let left = [1, 1, 1, 1, 2, 2, 2, 2];
    let right = [3, 3, 3, 3, 4, 4, 4, 4];
    let mixed = interleave(&[(1, &left), (1, &right)], 2).unwrap();
    assert_eq!(mixed, [1, 1, 1, 1, 3, 3, 3, 3, 2, 2, 2, 2, 4, 4, 4, 4]);
    assert_eq!(interleave(&[(2, &left)], 2).unwrap(), left);
}

#[test]
fn unexpected_audio_layouts_are_rejected() {
    let cases: [&[(u32, &[u8])]; 6] = [
        &[],
        &[(1, &[0; 4])],
        &[(2, &[0; 4])],
        &[(1, &[0; 4]), (1, &[0; 8])],
        &[(1, &[0; 3]), (1, &[0; 3])],
        &[(2, &[0; 4]), (1, &[0; 4])],
    ];
    for planes in cases {
        assert_eq!(interleave(planes, 2), Err(LayoutError::Audio), "{planes:?}");
    }
    assert_eq!(interleave(&[], 0), Err(LayoutError::Audio));
}

#[test]
fn a_full_queue_blocks_until_read_or_stopped() {
    let (sink, events) = EventSink::channel(1);
    assert!(sink.send(CaptureEvent::Closed));
    let waiting = {
        let sink = sink.clone();
        thread::spawn(move || sink.send(CaptureEvent::Closed))
    };
    events.recv().unwrap();
    assert!(waiting.join().unwrap());
    let blocked = {
        let sink = sink.clone();
        thread::spawn(move || sink.send(CaptureEvent::Closed))
    };
    sink.stop();
    assert!(!blocked.join().unwrap());
    assert!(!sink.send(CaptureEvent::Closed));
}

#[test]
fn stopping_one_session_leaves_the_others_running() {
    let (sink, events) = EventSink::channel(4);
    let (first, second) = (sink.session(), sink.session());
    first.stop();
    assert!(!first.send(CaptureEvent::Closed));
    assert!(second.send(CaptureEvent::Closed));
    drop(events);
    assert!(!second.send(CaptureEvent::Closed));
}

#[test]
fn reports_only_real_size_changes() {
    let mut size = SizeTracker::default();
    assert!(!size.changed(640, 360));
    assert!(!size.changed(640, 360));
    assert!(size.changed(800, 600));
    assert!(!size.changed(800, 600));
}

fn admitted(period_micros: u64, jitter_micros: u64) -> usize {
    let mut limiter = FrameLimiter::default();
    (0..)
        .map(|i| 1_000_000 + i * period_micros + (i % 2) * jitter_micros)
        .take_while(|&at| at < 11_000_000)
        .filter(|&at| limiter.admits(Duration::from_micros(at)))
        .count()
}

#[test]
fn delivers_at_most_sixty_frames_a_second() {
    assert_eq!(admitted(16_667, 0), 600);
    assert_eq!(admitted(16_667, 1_500), 600);
    assert_eq!(admitted(33_333, 0), 301);
    for period in [1_000, 6_944, 8_333] {
        let count = admitted(period, 0);
        assert!((590..=602).contains(&count), "{period}: {count}");
    }
}
