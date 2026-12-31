use std::time::Duration;

use animemoria_media::{AudioFormat, MatroskaWriter, PixelLayout, Track, VideoFormat};

fn written(packets: &[(Track, Duration, &[u8])]) -> Vec<u8> {
    written_as(PixelLayout::Bgra, packets)
}

fn written_as(layout: PixelLayout, packets: &[(Track, Duration, &[u8])]) -> Vec<u8> {
    let video = VideoFormat {
        width: 4,
        height: 2,
        layout,
    };
    let audio = AudioFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let mut bytes = Vec::new();
    let mut writer = MatroskaWriter::new(&mut bytes, video, audio).unwrap();
    for (track, timestamp, data) in packets {
        writer.write(*track, *timestamp, data).unwrap();
    }
    bytes
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

#[test]
fn header_declares_both_tracks() {
    let bytes = written(&[]);
    assert!(bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]));
    for name in ["matroska", "V_UNCOMPRESSED", "BGRA", "A_PCM/FLOAT/IEEE"] {
        assert!(contains(&bytes, name.as_bytes()), "{name}");
    }
    assert!(contains(&bytes, &48_000f64.to_be_bytes()));
}

#[test]
fn header_declares_the_pixel_layout() {
    let bytes = written_as(PixelLayout::Nv12, &[]);
    assert!(contains(&bytes, b"NV12"));
    assert!(!contains(&bytes, b"BGRA"));
}

#[test]
fn packet_carries_track_timestamp_and_data() {
    let header = written(&[]).len();
    let at = Duration::from_millis(1_500);
    let bytes = written(&[(Track::Audio, at, b"abc")]);
    let cluster = &bytes[header..];
    assert_eq!(&cluster[..4], &[0x1F, 0x43, 0xB6, 0x75]);
    let declared = u64::from_be_bytes(cluster[4..12].try_into().unwrap()) & (u64::MAX >> 8);
    assert_eq!(declared as usize, cluster.len() - 12);
    assert!(contains(cluster, &15_000u64.to_be_bytes()));
    assert!(cluster.ends_with(&[0x82, 0, 0, 0x80, b'a', b'b', b'c']));
}

#[test]
fn video_packets_use_the_first_track() {
    let bytes = written(&[(Track::Video, Duration::ZERO, b"v")]);
    assert!(bytes.ends_with(&[0x81, 0, 0, 0x80, b'v']));
}
