#![forbid(unsafe_code)]
//! Unpublished evidence fixture, not a proposed production API.
#![cfg(test)]

use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, Cursor},
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

struct Service {
    prefix: String,
    calls: AtomicUsize,
}

#[derive(Default)]
struct App {
    singleton: OnceLock<Arc<Service>>,
}

impl App {
    fn service(&self, prefix: &str) -> Arc<Service> {
        self.singleton
            .get_or_init(|| {
                Arc::new(Service {
                    prefix: prefix.into(),
                    calls: AtomicUsize::new(0),
                })
            })
            .clone()
    }
}

struct Invocation<'a> {
    environment: &'a BTreeMap<String, String>,
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
    diagnostics: Vec<u8>,
    directory: &'a Path,
}

fn record(app: &App, invocation: &mut Invocation<'_>, lane: &str) -> io::Result<Arc<Service>> {
    let prefix = invocation
        .environment
        .get("COCONSOLE_SPIKE_PREFIX")
        .ok_or_else(|| io::Error::other("missing fixture prefix"))?;
    let service = app.service(prefix);
    let call = service.calls.fetch_add(1, Ordering::Relaxed) + 1;
    let mut input = String::new();
    invocation.input.read_line(&mut input)?;
    let result = format!("{}:{lane}:{call}:{}\n", service.prefix, input.trim_end());
    invocation.output.extend_from_slice(result.as_bytes());
    invocation
        .diagnostics
        .extend_from_slice(format!("{prefix}:trace\n").as_bytes());
    fs::write(invocation.directory.join("receipt.txt"), result)?;
    Ok(service)
}

fn execute_sync(app: &App, invocation: &mut Invocation<'_>) -> io::Result<Arc<Service>> {
    record(app, invocation, "sync")
}

async fn execute_async(app: &App, invocation: &mut Invocation<'_>) -> io::Result<Arc<Service>> {
    // Deliberately yield across the async boundary, without selecting a runtime.
    let mut yielded = false;
    std::future::poll_fn(|context| {
        if std::mem::replace(&mut yielded, true) {
            std::task::Poll::Ready(())
        } else {
            context.waker().wake_by_ref();
            std::task::Poll::Pending
        }
    })
    .await;
    record(app, invocation, "async")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        pin::pin,
        sync::Barrier,
        task::{Context, Poll, Wake, Waker},
    };

    // Test-only declaration: no edit to a production container or process globals.
    struct FixtureSpec {
        prefix: &'static str,
        input: &'static str,
        asynchronous: bool,
    }

    struct WakeCount(AtomicUsize);

    impl Wake for WakeCount {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn drive_fixture<T>(future: impl Future<Output = T>) -> T {
        let mut future = pin!(future);
        let signals = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = Waker::from(signals.clone());
        let mut context = Context::from_waker(&waker);
        assert!(future.as_mut().poll(&mut context).is_pending());
        assert_eq!(signals.0.load(Ordering::Relaxed), 1);
        match future.as_mut().poll(&mut context) {
            Poll::Ready(result) => result,
            Poll::Pending => panic!("this fixture must complete after one yield"),
        }
    }

    fn isolated(spec: FixtureSpec, barrier: &Barrier) -> (Arc<Service>, tempfile::TempDir) {
        let app = App::default();
        let environment = BTreeMap::from([("COCONSOLE_SPIKE_PREFIX".into(), spec.prefix.into())]);
        let directory = tempfile::tempdir().unwrap();
        let mut invocation = Invocation {
            environment: &environment,
            input: Cursor::new(spec.input.as_bytes().to_vec()),
            output: Vec::new(),
            diagnostics: Vec::new(),
            directory: directory.path(),
        };

        assert!(
            app.singleton.get().is_none(),
            "fixture container remains lazy"
        );
        barrier.wait();
        let (service, lane) = if spec.asynchronous {
            (
                drive_fixture(execute_async(&app, &mut invocation)).unwrap(),
                "async",
            )
        } else {
            (execute_sync(&app, &mut invocation).unwrap(), "sync")
        };

        // A repeated resolution inside each app has identical identity.
        assert!(Arc::ptr_eq(&service, &app.service(spec.prefix)));
        let expected = format!("{}:{lane}:1:{}\n", spec.prefix, spec.input.trim_end());
        assert_eq!(invocation.output, expected.as_bytes());
        assert_eq!(
            invocation.diagnostics,
            format!("{}:trace\n", spec.prefix).as_bytes()
        );
        assert_eq!(
            fs::read(directory.path().join("receipt.txt")).unwrap(),
            expected.as_bytes()
        );
        (service, directory)
    }

    #[test]
    fn concurrent_fixtures_isolate_environment_streams_files_and_services() {
        let original_process_value = std::env::var_os("COCONSOLE_SPIKE_PREFIX");
        let barrier = Barrier::new(2);
        let (left, right) = std::thread::scope(|scope| {
            let left = scope.spawn(|| {
                isolated(
                    FixtureSpec {
                        prefix: "left",
                        input: "alpha\n",
                        asynchronous: false,
                    },
                    &barrier,
                )
            });
            let right = scope.spawn(|| {
                isolated(
                    FixtureSpec {
                        prefix: "right",
                        input: "beta\n",
                        asynchronous: true,
                    },
                    &barrier,
                )
            });
            (left.join().unwrap(), right.join().unwrap())
        });
        assert!(!Arc::ptr_eq(&left.0, &right.0));
        assert_ne!(left.1.path(), right.1.path());
        assert_eq!(left.0.calls.load(Ordering::Relaxed), 1);
        assert_eq!(right.0.calls.load(Ordering::Relaxed), 1);
        assert_eq!(
            std::env::var_os("COCONSOLE_SPIKE_PREFIX"),
            original_process_value
        );
    }

    #[test]
    fn shared_control_detects_prefix_and_identity_cross_talk() {
        let shared = App::default();
        let left = shared.service("left");
        let right = shared.service("right");
        assert!(Arc::ptr_eq(&left, &right));
        assert_eq!(right.prefix, "left"); // Observable failure of the promised isolation.
    }
}
