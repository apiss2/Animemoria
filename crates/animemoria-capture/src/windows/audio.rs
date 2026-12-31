use std::collections::VecDeque;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};

use animemoria_media::AudioFormat;
use wasapi::{
    AudioCaptureClient, AudioClient, Direction, Handle, SampleType, StreamMode, WaveFormat,
};

use super::{keep_multithreaded_apartment, platform};
use crate::{AudioSource, CaptureError, CaptureEvent, CaptureSession, EventSink, ticks_to_time};

pub const APPLICATION_AUDIO: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 2,
};

pub struct WindowsAudio;

impl AudioSource for WindowsAudio {
    fn start(
        &self,
        process_id: u32,
        sink: EventSink,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let sink = sink.session();
        let (ready, started) = channel();
        let worker = {
            let sink = sink.clone();
            thread::spawn(move || run(process_id, &sink, &ready))
        };
        started.recv().map_err(platform)??;
        Ok(Box::new(AudioSession {
            sink,
            worker: Some(worker),
        }))
    }
}

struct AudioSession {
    sink: EventSink,
    worker: Option<JoinHandle<()>>,
}

impl AudioSession {
    fn halt(&mut self) -> Result<(), CaptureError> {
        self.sink.stop();
        self.worker.take().map_or(Ok(()), |worker| {
            worker.join().map_err(|_| platform("audio thread panicked"))
        })
    }
}

impl CaptureSession for AudioSession {
    fn stop(mut self: Box<Self>) -> Result<(), CaptureError> {
        self.halt()
    }
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        self.halt().ok();
    }
}

struct Stream {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: Handle,
}

fn open(process_id: u32) -> Result<Stream, CaptureError> {
    keep_multithreaded_apartment()?;
    let client = loopback(process_id)?;
    let (event, capture) = handles(&client)?;
    client.start_stream().map_err(platform)?;
    Ok(Stream {
        client,
        capture,
        event,
    })
}

fn handles(client: &AudioClient) -> Result<(Handle, AudioCaptureClient), CaptureError> {
    let event = client.set_get_eventhandle().map_err(platform)?;
    let capture = client.get_audiocaptureclient().map_err(platform)?;
    Ok((event, capture))
}

fn loopback(process_id: u32) -> Result<AudioClient, CaptureError> {
    let format = WaveFormat::new(
        32,
        32,
        SampleType::Float,
        APPLICATION_AUDIO.sample_rate as usize,
        APPLICATION_AUDIO.channels.into(),
        None,
    );
    let mut client = AudioClient::new_application_loopback_client(process_id, true)
        .join()
        .map_err(platform)?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 0,
    };
    client
        .initialize_client(&format, Direction::Capture, mode, None)
        .map_err(platform)?;
    Ok(client)
}

fn run(process_id: u32, sink: &EventSink, ready: &Sender<Result<(), CaptureError>>) {
    let stream = match open(process_id) {
        Ok(stream) => stream,
        Err(error) => {
            ready.send(Err(error)).ok();
            return;
        }
    };
    ready.send(Ok(())).ok();
    if let Err(error) = pump(&stream, sink) {
        sink.send(CaptureEvent::Failed(error));
    }
    stream.client.stop_stream().ok();
}

fn pump(stream: &Stream, sink: &EventSink) -> Result<(), CaptureError> {
    let mut bytes = VecDeque::new();
    while !sink.stopped() {
        if stream.event.wait_for_event(100).is_ok() {
            drain(&stream.capture, &mut bytes, sink)?;
        }
    }
    Ok(())
}

fn drain(
    capture: &AudioCaptureClient,
    bytes: &mut VecDeque<u8>,
    sink: &EventSink,
) -> Result<(), CaptureError> {
    while capture
        .get_next_packet_size()
        .map_err(platform)?
        .unwrap_or(0)
        > 0
    {
        let info = capture.read_from_device_to_deque(bytes).map_err(platform)?;
        let at = ticks_to_time(info.timestamp);
        let samples = bytes.drain(..).collect();
        if !sink.send(CaptureEvent::Audio { at, samples }) {
            break;
        }
    }
    Ok(())
}
