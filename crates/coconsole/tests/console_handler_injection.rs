//! Stage 06.04 / #13: handlers receive the composed `Console`
//! facade as a shared singleton (`Arc<Console>`) through
//! frozen-service injection, so every invocation writes through the
//! same per-stream locks. The facade is built once at the
//! composition root over injected streams, so the handler writes
//! land in the test buffers with no process-global stream mutation.

use std::sync::{Arc, Mutex, OnceLock};

use coconsole::{
    __internal::{SyncOutcome, execute_root},
    Application, Console, Services, command,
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use coconsole::{Console, Streams, singleton};

    use super::{stderr_buffer, stdout_buffer};

    pub static CONSOLE_BUILDS: AtomicUsize = AtomicUsize::new(0);

    /// Composition-root factory for the facade under test. Singleton
    /// lifetime: every resolution shares the same facade (and thus
    /// the same per-stream locks) instead of building fresh streams
    /// per invocation.
    #[singleton]
    pub fn console() -> Console {
        CONSOLE_BUILDS.fetch_add(1, Ordering::SeqCst);
        Console::with_streams(Streams::new(
            Cursor::new(Vec::new()),
            stdout_buffer(),
            stderr_buffer(),
        ))
    }
}

static CONSOLE_PTRS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

#[command]
fn show(console: Arc<Console>) -> String {
    CONSOLE_PTRS
        .lock()
        .unwrap()
        .push(Arc::as_ptr(&console) as usize);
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

    for _ in 0..2 {
        let outcome = execute_root(&app, None, ["tool"]).unwrap();
        let SyncOutcome::Returned(value) = outcome else {
            panic!("expected native handler result");
        };
        assert_eq!(*value.downcast::<String>().unwrap(), "done");
    }
    // One facade built for both invocations: resolutions share the
    // same locked streams rather than interleaving across rebuilds.
    assert_eq!(
        declarations::CONSOLE_BUILDS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    let ptrs = CONSOLE_PTRS.lock().unwrap();
    assert_eq!(ptrs.len(), 2);
    assert_eq!(ptrs[0], ptrs[1]);
    assert_eq!(stdout_buffer().text(), "injected-out\ninjected-out\n");
    assert_eq!(stderr_buffer().text(), "injected-err\ninjected-err\n");
}
