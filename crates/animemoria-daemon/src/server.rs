use std::sync::mpsc::{Sender, channel};
use std::thread;

use animemoria_ipc::{Connection, Endpoint, IpcError, Message, Server};

use crate::Event;

pub fn serve(server: Server, events: Sender<Event>) {
    thread::spawn(move || {
        while let Ok(connection) = server.accept() {
            let events = events.clone();
            thread::spawn(move || {
                if let Err(error) = converse(connection, &events) {
                    tracing::warn!(%error, "client connection failed");
                }
            });
        }
    });
}

pub fn show_running_instance(endpoint: &Endpoint) -> Result<(), IpcError> {
    let mut connection = Connection::open(endpoint)?;
    connection.send(&Message::ShowEditor { capture: None })?;
    connection.receive()?;
    Ok(())
}

fn converse(mut connection: Connection, events: &Sender<Event>) -> Result<(), IpcError> {
    while let Some(request) = connection.receive()? {
        let (reply, answer) = channel();
        if events.send(Event::Request(request, reply)).is_err() {
            break;
        }
        let Ok(answer) = answer.recv() else {
            break;
        };
        connection.send(&answer)?;
    }
    Ok(())
}
