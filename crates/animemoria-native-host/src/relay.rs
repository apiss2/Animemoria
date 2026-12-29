use std::io::{Read, Write};

use animemoria_ipc::{Connection, Endpoint, IpcError, Message, PlaybackReport, VideoBox};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{MessageError, read_message, write_message};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request {
    Playback(Box<Playback>),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Playback {
    tab_title: String,
    playing: bool,
    position: Option<f64>,
    video: Option<Element>,
    service: Option<String>,
    work_title: Option<String>,
    episode: Option<String>,
    url: Option<String>,
    confidence: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Element {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    inner_width: f64,
    inner_height: f64,
    device_pixel_ratio: f64,
    video_width: u32,
    video_height: u32,
}

fn message(value: Value) -> Result<Message, serde_json::Error> {
    let Request::Playback(playback) = serde_json::from_value(value)?;
    Ok(Message::Playback(PlaybackReport {
        window_title: playback.tab_title,
        playing: playback.playing,
        position_seconds: playback.position,
        video: playback.video.map(|element| VideoBox {
            left: element.left,
            top: element.top,
            width: element.width,
            height: element.height,
            inner_width: element.inner_width,
            inner_height: element.inner_height,
            device_pixel_ratio: element.device_pixel_ratio,
            video_width: element.video_width,
            video_height: element.video_height,
        }),
        service: playback.service,
        work_title: playback.work_title,
        episode: playback.episode,
        url: playback.url,
        confidence: playback.confidence,
    }))
}

struct Resident {
    endpoint: Endpoint,
    connection: Option<Connection>,
}

impl Resident {
    fn ask(&mut self, request: &Message) -> Result<Message, IpcError> {
        if let Some(answer) = self.connection.as_mut().map(|c| exchange(c, request))
            && answer.is_ok()
        {
            return answer;
        }
        self.connection = None;
        let mut connection = Connection::open(&self.endpoint)?;
        let answer = exchange(&mut connection, request)?;
        self.connection = Some(connection);
        Ok(answer)
    }
}

fn exchange(connection: &mut Connection, request: &Message) -> Result<Message, IpcError> {
    connection.send(request)?;
    connection.receive()?.ok_or(IpcError::Truncated)
}

fn answer(resident: &mut Resident, value: Value) -> Value {
    let failed = |error: String| json!({"ok": false, "error": error});
    let request = match message(value) {
        Ok(request) => request,
        Err(error) => return failed(error.to_string()),
    };
    match resident.ask(&request) {
        Ok(Message::Accepted) => json!({"ok": true}),
        Ok(Message::Rejected { reason }) => failed(reason),
        Ok(_) => failed("unexpected answer".to_owned()),
        Err(error) => failed(error.to_string()),
    }
}

pub fn relay(
    input: &mut impl Read,
    output: &mut impl Write,
    endpoint: Endpoint,
) -> Result<(), MessageError> {
    let mut resident = Resident {
        endpoint,
        connection: None,
    };
    while let Some(value) = read_message(input)? {
        write_message(output, &answer(&mut resident, value))?;
    }
    Ok(())
}
