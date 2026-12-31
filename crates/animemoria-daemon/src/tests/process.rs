use std::sync::mpsc::channel;
use std::thread;

use crate::Event;
use crate::server::{serve, show_running_instance};
use animemoria_ipc::{Connection, Endpoint, Message, Server};

#[test]
fn requests_from_other_processes_reach_the_core_and_are_answered() {
    let endpoint = Endpoint::new(&format!("animemoria-daemon-test-{}", std::process::id()));
    let (events, inbox) = channel();
    serve(Server::bind(&endpoint).unwrap(), events);
    let core = thread::spawn(move || {
        let mut requests = Vec::new();
        for event in inbox.iter().take(3) {
            let Event::Request(request, reply) = event else {
                panic!("only requests are expected");
            };
            requests.push(request);
            reply.send(Message::Accepted).unwrap();
        }
        requests
    });
    let mut client = Connection::open(&endpoint).unwrap();
    for request in [Message::GetState, Message::GetSettings] {
        client.send(&request).unwrap();
        assert_eq!(client.receive().unwrap(), Some(Message::Accepted));
    }
    show_running_instance(&endpoint).unwrap();
    assert_eq!(
        core.join().unwrap(),
        [
            Message::GetState,
            Message::GetSettings,
            Message::ShowEditor { capture: None }
        ]
    );
}
