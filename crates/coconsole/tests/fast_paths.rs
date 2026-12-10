//! Help, version and supported introspection are fast paths (#210, SPEC-13):
//! every executor parses first and returns display text before selecting a
//! handler, resolving a service, or starting a runtime. Each test pins the
//! zero construction counters after display requests, then proves the
//! counters are wired with a positive control: one ordinary invocation
//! constructs the service exactly once and runs the handler once. The
//! synchronous-root case is already pinned in `handler_injection.rs`. The
//! Tokio executors add a nested-runtime proof: display text is returned from
//! inside a caller-owned runtime, where an invocation would instead be
//! refused before creating a second runtime.

use std::{
    future::Future,
    pin::Pin,
    sync::atomic::{AtomicUsize, Ordering},
    task::{Context, Poll, Waker},
};

use coconsole::{
    __internal::{
        ParseOutcome, Parser, SyncOutcome, execute_nested, execute_nested_async, execute_root,
        execute_root_async,
    },
    Application, Commands, Services, command,
};

#[cfg(feature = "tokio")]
use coconsole::__internal::{TokioFlavor, execute_nested_tokio, execute_root_tokio};

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future: Pin<Box<F>> = Box::pin(future);
    loop {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn display_text(outcome: SyncOutcome) -> String {
    match outcome {
        SyncOutcome::Display(text) => text,
        other => panic!("expected display text, got {other:?}"),
    }
}

fn returned_string(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result, got {outcome:?}");
    };
    *value.downcast::<String>().unwrap()
}

#[cfg(feature = "tokio")]
fn outer_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
}

#[test]
fn sync_nested_display_constructs_no_services() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Repo(pub u32);

        #[service]
        pub fn repo() -> Repo {
            Repo(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn show(repo: declarations::Repo) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        format!("repo:{}", repo.0)
    }

    let mut services = Services::new();
    services.register(declarations::repo::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    let run = |args: &[&str]| {
        execute_nested(
            "tool",
            &commands,
            &[],
            Some(&registry),
            None,
            Some("1.2.3"),
            args.iter().copied(),
        )
        .unwrap()
    };

    assert!(display_text(run(&["tool", "--help"])).contains("Usage: tool"));
    assert!(display_text(run(&["tool", "show", "--help"])).contains("tool show"));
    assert!(display_text(run(&["tool", "help", "show"])).contains("tool show"));
    assert_eq!(
        display_text(run(&["tool", "--version"])).trim(),
        "tool 1.2.3"
    );
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    assert_eq!(returned_string(run(&["tool", "show"])), "repo:1");
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn async_root_display_constructs_no_services() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static DEPOT_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static BASE_BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Depot(pub u32);
        pub struct Base(pub u32);

        #[service]
        pub async fn depot() -> Depot {
            Depot(DEPOT_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 40)
        }

        #[service]
        pub fn base() -> Base {
            Base(BASE_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 2)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn total(depot: declarations::Depot, base: declarations::Base) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        (depot.0 + base.0).to_string()
    }

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    services.register(declarations::base::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(total::COMMAND)
        .unwrap();

    for flag in ["--help", "--version"] {
        let outcome = block_on(execute_root_async(&app, Some("1.2.3"), ["tool", flag])).unwrap();
        let text = display_text(outcome);
        if flag == "--help" {
            assert!(text.contains("Usage: tool"), "{text}");
        } else {
            assert_eq!(text.trim(), "tool 1.2.3");
        }
    }
    assert_eq!(declarations::DEPOT_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(declarations::BASE_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    let outcome = block_on(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned_string(outcome), "42");
    assert_eq!(declarations::DEPOT_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(declarations::BASE_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn async_nested_display_constructs_no_services() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Depot(pub u32);

        #[service]
        pub async fn depot() -> Depot {
            Depot(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 40)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn show(depot: declarations::Depot) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        format!("depot:{}", depot.0)
    }

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    let run = |args: &[&str]| {
        block_on(execute_nested_async(
            "tool",
            &commands,
            &[],
            Some(&registry),
            None,
            Some("1.2.3"),
            args.iter().copied(),
        ))
        .unwrap()
    };

    assert!(display_text(run(&["tool", "--help"])).contains("Usage: tool"));
    assert!(display_text(run(&["tool", "show", "--help"])).contains("tool show"));
    assert_eq!(
        display_text(run(&["tool", "--version"])).trim(),
        "tool 1.2.3"
    );
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    assert_eq!(returned_string(run(&["tool", "show"])), "depot:40");
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn parser_introspection_constructs_no_services() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Repo(pub u32);

        #[service]
        pub fn repo() -> Repo {
            Repo(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn show(repo: declarations::Repo) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        format!("repo:{}", repo.0)
    }

    let mut services = Services::new();
    services.register(declarations::repo::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();
    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    let root = Parser::root(&app).unwrap().with_version("1.2.3");
    assert!(root.help(&[]).unwrap().contains("Usage: tool"));
    assert_eq!(root.help(&["missing"]), None);
    assert!(matches!(
        root.parse(["tool", "--help"]).unwrap(),
        ParseOutcome::Help(_)
    ));
    match root.parse(["tool", "-V"]).unwrap() {
        ParseOutcome::Version(text) => assert_eq!(text.trim(), "tool 1.2.3"),
        other => panic!("expected version display, got {other:?}"),
    }

    let nested = Parser::nested("tool", &commands, &[])
        .unwrap()
        .with_version("1.2.3");
    assert!(nested.help(&[]).unwrap().contains("Usage: tool"));
    assert!(nested.help(&["show"]).unwrap().contains("tool show"));
    match nested.parse(["tool", "help", "show"]).unwrap() {
        ParseOutcome::Help(text) => assert!(text.contains("tool show"), "{text}"),
        other => panic!("expected help display, got {other:?}"),
    }

    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned_string(outcome), "repo:1");
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "tokio")]
#[test]
fn tokio_root_display_starts_no_runtime_or_service() {
    use tokio::runtime::Handle;

    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Depot(pub u32);

        #[service]
        pub async fn depot() -> Depot {
            Depot(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 40)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn total(depot: declarations::Depot) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        depot.0.to_string()
    }

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(total::COMMAND)
        .unwrap();

    assert!(Handle::try_current().is_err());
    let text = display_text(execute_root_tokio(&app, Some("1.2.3"), ["tool", "--help"]).unwrap());
    assert!(text.contains("Usage: tool"), "{text}");
    let text =
        display_text(execute_root_tokio(&app, Some("1.2.3"), ["tool", "--version"]).unwrap());
    assert_eq!(text.trim(), "tool 1.2.3");
    assert!(Handle::try_current().is_err());

    // Inside a caller-owned runtime an invocation is refused as nested; a
    // display result here proves parsing returned before any runtime start.
    outer_runtime().block_on(async {
        let text =
            display_text(execute_root_tokio(&app, Some("1.2.3"), ["tool", "--help"]).unwrap());
        assert!(text.contains("Usage: tool"), "{text}");
        let text =
            display_text(execute_root_tokio(&app, Some("1.2.3"), ["tool", "--version"]).unwrap());
        assert_eq!(text.trim(), "tool 1.2.3");
    });
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    let outcome = execute_root_tokio(&app, None, ["tool"]).unwrap();
    assert_eq!(returned_string(outcome), "40");
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "tokio")]
#[test]
fn tokio_nested_display_starts_no_runtime_or_service() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Depot(pub u32);

        #[service]
        pub async fn depot() -> Depot {
            Depot(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 40)
        }
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    async fn show(depot: declarations::Depot) -> String {
        CALLS.fetch_add(1, Ordering::SeqCst);
        format!("depot:{}", depot.0)
    }

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    let run = |args: &[&str]| {
        execute_nested_tokio(
            "tool",
            &commands,
            &[],
            Some(&registry),
            None,
            Some("1.2.3"),
            TokioFlavor::CurrentThread,
            args.iter().copied(),
        )
        .unwrap()
    };

    assert!(display_text(run(&["tool", "--help"])).contains("Usage: tool"));
    assert!(display_text(run(&["tool", "show", "--help"])).contains("tool show"));
    assert_eq!(
        display_text(run(&["tool", "--version"])).trim(),
        "tool 1.2.3"
    );

    outer_runtime().block_on(async {
        assert!(display_text(run(&["tool", "--help"])).contains("Usage: tool"));
        assert_eq!(
            display_text(run(&["tool", "--version"])).trim(),
            "tool 1.2.3"
        );
    });
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    assert_eq!(returned_string(run(&["tool", "show"])), "depot:40");
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}
