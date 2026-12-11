//! Stage 06.04 / #13: handlers receive the composed `Console`
//! facade by value through frozen-service injection. The facade is
//! built once at the composition root over injected streams, so the
//! handler writes land in the test buffers with no process-global
//! stream mutation.

use std::io::Cursor;
use std::sync::OnceLock;

use coconsole::{
    __internal::{SyncOutcome, execute_root},
    Application, Console, Services, Streams, command, service,
};
use coconsole_test_support::SharedBuffer;

fn stdout_buffer() -> SharedBuffer {
    static BUFFER: OnceLock<SharedBuffer> = OnceLock::new();
    BUFFER.get_or_init(SharedBuffer::new).clone()
}

fn stderr_buffer() -> SharedBuffer {
    static BUFFER: OnceLock<SharedBuffer> = OnceLock::new();
    BUFFER.get_or_init(SharedBuffer::new).clone()
}

mod declarations {
    use std::io::Cursor;

    use coconsole::{Console, Streams, service};

    use super::{stderr_buffer, stdout_buffer};

    /// Composition-root factory for the facade under test: one
    /// `Console` over in-memory stream roles.
    #[service]
    pub fn console() -> Console {
        Console::with_streams(Streams::new(
            Cursor::new(Vec::new()),
            stdout_buffer(),
            stderr_buffer(),
        ))
    }
}

#[command]
fn show(console: Console) -> String {
    console.write_stdout(b"injected-out\n").unwrap();
    console.write_stderr(b"injected-err\n").unwrap();
    "done".to_owned()
}

#[test]
fn handler_receives_the_console_facade_by_value_through_services() {
    let mut services = Services::new();
    services.register(declarations::console::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();

    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "done");
    assert_eq!(stdout_buffer().text(), "injected-out\n");
    assert_eq!(stderr_buffer().text(), "injected-err\n");
}
