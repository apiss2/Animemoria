use std::collections::{HashMap, HashSet};
use std::thread;
use std::time::Duration;

use animemoria_core::{Playback, WindowState};

use crate::audio::interleave;
use crate::frame::{
    FrameLimiter, FramePlanner, LayoutError, Plane, SizeTracker, counter_to_time, pack_nv12,
    pack_rows, ticks_to_time,
};
use crate::processes::{Process, owners_of};
use crate::{CaptureEvent, EventSink, WindowInfo};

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

#[test]
fn plans_even_frames_and_reports_resizes() {
    let mut planner = FramePlanner::default();
    let first = planner.plan(10_000_000, 1283, 721).unwrap();
    assert_eq!(first.at, Duration::from_secs(1));
    assert_eq!(
        (first.width, first.height, first.resized),
        (1282, 720, None)
    );
    assert_eq!(planner.plan(10_000_001, 1283, 721), None);
    let next = planner.plan(10_200_000, 800, 600).unwrap();
    assert_eq!(next.resized, Some((800, 600)));
}

#[test]
fn skips_frames_that_cannot_be_encoded() {
    let mut planner = FramePlanner::default();
    assert_eq!(planner.plan(-1, 640, 360), None);
    assert_eq!(planner.plan(10_000_000, 1, 360), None);
    assert_eq!(planner.plan(10_000_000, 640, 1), None);
    assert!(planner.plan(10_000_000, 2, 2).is_some());
    assert_eq!(ticks_to_time(u64::MAX), Duration::from_nanos(u64::MAX));
}

#[test]
fn packs_both_planes_of_a_padded_nv12_picture() {
    let mapped = [1, 2, 0, 3, 4, 0, 5, 6, 0];
    assert_eq!(pack_nv12(&mapped, 3, 2, 2).unwrap(), [1, 2, 3, 4, 5, 6]);
    for (length, pitch) in [(5, 3), (8, 3), (9, usize::MAX), (9, 1)] {
        let result = pack_nv12(&mapped[..length], pitch, 2, 2);
        assert_eq!(result, Err(LayoutError::Plane), "{length} {pitch}");
    }
}

fn processes(list: &[(u32, u32, &str)]) -> HashMap<u32, Process> {
    list.iter()
        .map(|&(id, parent, name)| {
            let name = name.to_owned();
            (id, Process { parent, name })
        })
        .collect()
}

#[test]
fn a_playing_child_process_counts_for_its_own_program_only() {
    let table = processes(&[
        (1, 0, "explorer.exe"),
        (2, 1, "chrome.exe"),
        (3, 2, "Chrome.exe"),
        (4, 3, "chrome.exe"),
    ]);
    assert_eq!(owners_of(&table, &[4]), HashSet::from([2, 3, 4]));
    assert_eq!(owners_of(&table, &[9]), HashSet::from([9]));
    assert!(owners_of(&table, &[]).is_empty());
}

#[test]
fn a_loop_in_the_process_table_ends() {
    let table = processes(&[(5, 6, "a.exe"), (6, 5, "a.exe")]);
    assert_eq!(owners_of(&table, &[5]), HashSet::from([5, 6]));
}

#[test]
fn window_information_becomes_a_window_state() {
    let window = WindowInfo {
        id: 7,
        title: "player".into(),
        process_id: 1,
        browser: false,
        active: false,
        audible: true,
    };
    assert_eq!(
        window.state(Playback::Playing),
        WindowState {
            id: 7,
            playback: Playback::Playing,
            audible: true,
            active: false,
        }
    );
}

#[test]
fn converts_a_performance_counter_to_time() {
    let time = counter_to_time(25_000_000, 10_000_000);
    assert_eq!(time, Some(Duration::from_millis(2_500)));
    let long = counter_to_time(i64::MAX / 2, 10_000_000_000);
    assert_eq!(long.map(|t| t.as_secs()), Some(461_168_601));
    assert_eq!(counter_to_time(-1, 10), None);
    assert_eq!(counter_to_time(1, 0), None);
    assert_eq!(counter_to_time(i64::MAX, 1), None);
}
