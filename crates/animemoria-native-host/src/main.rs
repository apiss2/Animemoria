use std::io::{stdin, stdout};

use animemoria_ipc::Endpoint;
use animemoria_native_host::{MessageError, relay};

fn main() -> Result<(), MessageError> {
    relay(
        &mut stdin().lock(),
        &mut stdout().lock(),
        Endpoint::for_current_user(),
    )
}
