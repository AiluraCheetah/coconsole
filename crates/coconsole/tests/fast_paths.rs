//! Help, version and supported introspection are fast paths:
//! every executor parses first and returns display text before selecting a
//! handler, resolving a service, or starting a runtime. Each test pins the
//! zero construction counters after display requests, then proves the
//! counters are wired with a positive control: one ordinary invocation
//! constructs the service exactly once and runs the handler once. The
//! Tokio executors add a nested-runtime proof: display text is returned from
//! inside a caller-owned runtime, where an invocation would instead be
//! refused before creating a second runtime.

use std::sync::atomic::{AtomicUsize, Ordering};

use coconsole::{
    __internal::{
        ParseOutcome, Parser, SyncOutcome, execute_nested, execute_nested_async, execute_root,
        execute_root_async,
    },
    Application, Commands, Services, command,
};
use coconsole_test_support::complete;

#[cfg(feature = "tokio")]
use coconsole::__internal::{TokioFlavor, execute_nested_tokio, execute_root_tokio};

mod common;
#[cfg(feature = "tokio")]
use common::outer_runtime;
use common::returned;

fn display_text(outcome: SyncOutcome) -> String {
    match outcome {
        SyncOutcome::Display(text) => text,
        other => panic!("expected display text, got {other:?}"),
    }
}

/// Shared display-fast-path assertions for the nested executors: help and
/// version return display text without constructing services or running
/// the handler, then one ordinary invocation constructs exactly once.
fn assert_display_fast_path(
    run: impl Fn(&[&str]) -> SyncOutcome,
    builds: &AtomicUsize,
    calls: &AtomicUsize,
    expected: &str,
) {
    assert!(display_text(run(&["tool", "--help"])).contains("Usage: tool"));
    assert!(display_text(run(&["tool", "show", "--help"])).contains("tool show"));
    assert_eq!(
        display_text(run(&["tool", "--version"])).trim(),
        "tool 1.2.3"
    );
    assert_eq!(builds.load(Ordering::SeqCst), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(returned(run(&["tool", "show"])), expected);
    assert_eq!(builds.load(Ordering::SeqCst), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

/// One isolated fast-path fixture: a counting service plus a `show`
/// handler with fresh statics, generated per test so parallel tests
/// never share counters.
macro_rules! fast_path_show {
    (sync, $ty:ident, $svc:ident, $base:expr, $fmt:literal) => {
        mod declarations {
            use std::sync::atomic::{AtomicUsize, Ordering};

            use coconsole::service;

            pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

            pub struct $ty(pub u32);

            #[service]
            pub fn $svc() -> $ty {
                $ty(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + $base)
            }
        }

        static CALLS: AtomicUsize = AtomicUsize::new(0);

        #[command]
        fn show($svc: declarations::$ty) -> String {
            CALLS.fetch_add(1, Ordering::SeqCst);
            format!($fmt, $svc.0)
        }
    };
    (async, $ty:ident, $svc:ident, $base:expr, $fmt:literal) => {
        mod declarations {
            use std::sync::atomic::{AtomicUsize, Ordering};

            use coconsole::service;

            pub static BUILDS: AtomicUsize = AtomicUsize::new(0);

            pub struct $ty(pub u32);

            #[service]
            pub async fn $svc() -> $ty {
                $ty(BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + $base)
            }
        }

        static CALLS: AtomicUsize = AtomicUsize::new(0);

        #[command]
        async fn show($svc: declarations::$ty) -> String {
            CALLS.fetch_add(1, Ordering::SeqCst);
            format!($fmt, $svc.0)
        }
    };
}

#[test]
fn sync_nested_display_constructs_no_services() {
    fast_path_show!(sync, Repo, repo, 1, "repo:{}");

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

    assert!(display_text(run(&["tool", "help", "show"])).contains("tool show"));
    assert_display_fast_path(run, &declarations::BUILDS, &CALLS, "repo:1");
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
        let outcome = complete(execute_root_async(&app, Some("1.2.3"), ["tool", flag])).unwrap();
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

    let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
    assert_eq!(returned(outcome), "42");
    assert_eq!(declarations::DEPOT_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(declarations::BASE_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn async_nested_display_constructs_no_services() {
    fast_path_show!(async, Depot, depot, 40, "depot:{}");

    let mut services = Services::new();
    services.register(declarations::depot::SERVICE).unwrap();
    let registry = services.freeze();
    let commands = Commands::compose(|commands| {
        commands.register(show::COMMAND);
    })
    .unwrap();

    let run = |args: &[&str]| {
        complete(execute_nested_async(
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

    assert_display_fast_path(run, &declarations::BUILDS, &CALLS, "depot:40");
}

#[test]
fn parser_introspection_constructs_no_services() {
    fast_path_show!(sync, Repo, repo, 1, "repo:{}");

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
    assert_eq!(returned(outcome), "repo:1");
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
    assert_eq!(returned(outcome), "40");
    assert_eq!(declarations::BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "tokio")]
#[test]
fn tokio_nested_display_starts_no_runtime_or_service() {
    fast_path_show!(async, Depot, depot, 40, "depot:{}");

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

    outer_runtime().block_on(async {
        assert!(display_text(run(&["tool", "--help"])).contains("Usage: tool"));
        assert_eq!(
            display_text(run(&["tool", "--version"])).trim(),
            "tool 1.2.3"
        );
    });
    assert_display_fast_path(run, &declarations::BUILDS, &CALLS, "depot:40");
}
