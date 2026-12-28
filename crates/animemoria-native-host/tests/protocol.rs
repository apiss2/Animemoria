use std::io::Write;
use std::process::{Command, Stdio};

use animemoria_native_host::{MAX_MESSAGE_BYTES, MessageError, read_message, write_message};
use serde_json::{Value, json};

fn framed(body: &[u8]) -> Vec<u8> {
    let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(body);
    bytes
}

fn read(bytes: &[u8]) -> Result<Option<Value>, MessageError> {
    read_message(&mut &bytes[..])
}

#[test]
fn process_echoes_each_message_and_exits_at_end_of_input() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_animemoria-native-host"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = framed(br#"{"title":"a"}"#);
    input.extend(framed(b"[2]"));
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, input);
}

#[test]
fn malformed_streams_are_rejected() {
    assert!(matches!(read(b""), Ok(None)));
    assert!(matches!(read(b"\x01\x00"), Err(MessageError::Truncated)));
    assert!(matches!(
        read(b"\x05\x00\x00\x00{}"),
        Err(MessageError::Truncated)
    ));
    assert!(matches!(read(&framed(b"{")), Err(MessageError::Invalid(_))));
    let oversized = (MAX_MESSAGE_BYTES as u32 + 1).to_le_bytes();
    assert!(matches!(read(&oversized), Err(MessageError::TooLarge(_))));
}

#[test]
fn size_limit_is_inclusive() {
    let exact = json!("a".repeat(MAX_MESSAGE_BYTES - 2));
    let mut bytes = Vec::new();
    write_message(&mut bytes, &exact).unwrap();
    assert_eq!(read(&bytes).unwrap(), Some(exact));
    let over = json!("a".repeat(MAX_MESSAGE_BYTES - 1));
    assert!(matches!(
        write_message(&mut Vec::new(), &over),
        Err(MessageError::TooLarge(_))
    ));
}
