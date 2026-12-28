use std::io::{stdin, stdout};

use animemoria_native_host::{MessageError, read_message, write_message};

fn main() -> Result<(), MessageError> {
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    while let Some(message) = read_message(&mut input)? {
        write_message(&mut output, &message)?;
    }
    Ok(())
}
