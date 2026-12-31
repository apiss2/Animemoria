use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use core_graphics::window::{create_window_list, kCGWindowListOptionIncludingWindow};
use screencapturekit::prelude::*;
use screencapturekit::stream::delegate_trait::StreamCallbacks;

use super::platform;
use crate::{CaptureError, CaptureEvent, CaptureSession, EventSink};

pub enum Command {
    Resize((u32, u32)),
    Ended(String),
    Quit,
}

pub fn stream(
    filter: &SCContentFilter,
    configuration: &SCStreamConfiguration,
    control: Sender<Command>,
) -> SCStream {
    let ended = StreamCallbacks::new().on_stop(move |error| {
        control.send(Command::Ended(error.unwrap_or_default())).ok();
    });
    SCStream::new_with_delegate(filter, configuration, ended)
}

pub struct Running {
    pub stream: SCStream,
    pub configuration: SCStreamConfiguration,
    pub commands: Receiver<Command>,
    pub control: Sender<Command>,
    pub sink: EventSink,
}

impl Running {
    pub fn start(
        self,
        window: Option<u64>,
        resize: impl Fn(&SCStream, (u32, u32)) -> Result<SCStreamConfiguration, CaptureError>
        + Send
        + 'static,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        self.stream.start_capture().map_err(platform)?;
        let Self {
            stream,
            configuration,
            commands,
            control,
            sink,
        } = self;
        let worker = Worker {
            stream,
            applied: configuration,
            window,
            events: sink.clone(),
            resize,
        };
        Ok(Box::new(Session {
            sink,
            control,
            worker: Some(thread::spawn(move || worker.run(&commands))),
        }))
    }
}

struct Worker<R> {
    stream: SCStream,
    applied: SCStreamConfiguration,
    window: Option<u64>,
    events: EventSink,
    resize: R,
}

impl<R: Fn(&SCStream, (u32, u32)) -> Result<SCStreamConfiguration, CaptureError>> Worker<R> {
    fn run(mut self, commands: &Receiver<Command>) -> Result<(), CaptureError> {
        const EXISTENCE_CHECK: Duration = Duration::from_millis(500);
        while self.handle(commands.recv_timeout(EXISTENCE_CHECK)) {}
        let stopped = self.stream.stop_capture().map_err(platform);
        drop(self.applied);
        stopped
    }

    fn handle(&mut self, received: Result<Command, RecvTimeoutError>) -> bool {
        match received {
            Ok(Command::Resize(size)) => self.apply(size),
            Ok(Command::Ended(error)) => self.ended(error),
            Err(RecvTimeoutError::Timeout) => self.watch(),
            Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => return false,
        }
        true
    }

    fn apply(&mut self, size: (u32, u32)) {
        match (self.resize)(&self.stream, size) {
            Ok(configuration) => self.applied = configuration,
            Err(error) => {
                self.events.send(CaptureEvent::Failed(error));
            }
        }
    }

    fn watch(&mut self) {
        if self.window.is_some_and(|window| !exists(window)) {
            self.window = None;
            self.events.send(CaptureEvent::Closed);
        }
    }

    fn ended(&mut self, error: String) {
        let watched = self.window;
        self.watch();
        if watched == self.window {
            self.events
                .send(CaptureEvent::Failed(CaptureError::Platform(error)));
        }
    }
}

pub fn exists(window: u64) -> bool {
    u32::try_from(window)
        .ok()
        .and_then(|id| create_window_list(kCGWindowListOptionIncludingWindow, id))
        .is_some_and(|listed| !listed.is_empty())
}

struct Session {
    sink: EventSink,
    control: Sender<Command>,
    worker: Option<JoinHandle<Result<(), CaptureError>>>,
}

impl Session {
    fn halt(&mut self) -> Result<(), CaptureError> {
        self.sink.stop();
        self.control.send(Command::Quit).ok();
        self.worker.take().map_or(Ok(()), |worker| {
            worker
                .join()
                .map_err(|_| platform("capture thread panicked"))?
        })
    }
}

impl CaptureSession for Session {
    fn stop(mut self: Box<Self>) -> Result<(), CaptureError> {
        self.halt()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.halt().ok();
    }
}
