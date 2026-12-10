//! Sync handlers resolve unannotated parameters from a frozen registry.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use coconsole::{
    __internal::{SyncOutcome, execute_root},
    Application, Services, command,
};
use std::error::Error;

/// Finds `T` anywhere in an error's source chain.
fn find_in_chain<'a, T: Error + 'static>(error: &'a (dyn Error + 'static)) -> Option<&'a T> {
    let mut current: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(cause) = current {
        if let Some(found) = cause.downcast_ref::<T>() {
            return Some(found);
        }
        current = cause.source();
    }
    None
}

#[test]
fn root_mixed_cli_and_transitive_injected_services_are_lazy_and_shared() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::{service, singleton};

        pub static CONFIG_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static REPO_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static STORE_BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Config(pub u32);
        pub struct Repo(pub u32);
        pub struct Store(pub u32);

        #[service]
        pub fn config() -> Config {
            Config(CONFIG_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
        }

        #[service]
        pub fn repo(config: Config) -> Repo {
            REPO_BUILDS.fetch_add(1, Ordering::SeqCst);
            Repo(config.0 + 10)
        }

        #[singleton]
        pub fn store() -> Store {
            Store(STORE_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
        }
    }

    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);
    static STORE_PTRS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    #[command]
    fn show(#[arg] left: u32, repo: declarations::Repo, store: Arc<declarations::Store>) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        STORE_PTRS
            .lock()
            .unwrap()
            .push(Arc::as_ptr(&store) as usize);
        format!("{left}:{}:{}", repo.0, store.0)
    }

    use declarations::{CONFIG_BUILDS, REPO_BUILDS, STORE_BUILDS};

    let mut services = Services::new();
    services.register(declarations::config::SERVICE).unwrap();
    services.register(declarations::repo::SERVICE).unwrap();
    services.register(declarations::store::SERVICE).unwrap();
    let app = Application::new("tool")
        .services(services.freeze())
        .root(show::COMMAND)
        .unwrap();

    for flag in ["--help", "--version"] {
        let outcome = execute_root(&app, Some("0.1.0"), ["tool", flag]).unwrap();
        assert!(matches!(outcome, SyncOutcome::Display(_)));
    }
    assert_eq!(CONFIG_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(REPO_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(STORE_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);

    let err = execute_root(&app, None, ["tool", "bad"]).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert_eq!(CONFIG_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);

    let outcome = execute_root(&app, None, ["tool", "5"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "5:11:1");
    assert_eq!(CONFIG_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(REPO_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(STORE_BUILDS.load(Ordering::SeqCst), 1);

    // Transient repo/config construct again; the singleton store is shared.
    let outcome = execute_root(&app, None, ["tool", "6"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "6:12:1");
    assert_eq!(CONFIG_BUILDS.load(Ordering::SeqCst), 2);
    assert_eq!(REPO_BUILDS.load(Ordering::SeqCst), 2);
    assert_eq!(STORE_BUILDS.load(Ordering::SeqCst), 1);
    let ptrs = STORE_PTRS.lock().unwrap();
    assert_eq!(ptrs.len(), 2);
    assert_eq!(ptrs[0], ptrs[1]);
}

#[test]
fn trait_optional_and_error_paths_resolve_before_handler_effects() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::{service, singleton};

        pub static READER_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static BROKEN_BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub trait Read {
            fn value(&self) -> u8;
        }

        pub struct Local;
        impl Read for Local {
            fn value(&self) -> u8 {
                7
            }
        }

        pub struct Absent;
        pub struct Broken;

        #[singleton(bind(reader = dyn Read))]
        pub fn local() -> Local {
            READER_BUILDS.fetch_add(1, Ordering::SeqCst);
            Local
        }

        #[service]
        pub fn broken() -> Result<Broken, &'static str> {
            BROKEN_BUILDS.fetch_add(1, Ordering::SeqCst);
            Err("boom-constructor")
        }

        #[service]
        pub fn label() -> String {
            "present".to_owned()
        }
    }

    use declarations::{BROKEN_BUILDS, READER_BUILDS, Read};

    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn show(local: Arc<declarations::Local>, reader: Arc<dyn Read>) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let local_dyn: Arc<dyn Read> = local.clone();
        format!("{}:{}", local_dyn.value(), Arc::ptr_eq(&reader, &local_dyn))
    }

    #[command]
    fn fragility(#[arg] _label: String, broken: declarations::Broken) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = broken;
        "ran".to_owned()
    }

    #[command]
    fn optional_only(absent: Option<declarations::Absent>) -> String {
        format!("{}", absent.is_none())
    }

    #[command]
    fn optional_reader_only(absent_reader: Option<Arc<dyn Read>>) -> String {
        format!("{}", absent_reader.is_none())
    }

    #[command]
    fn with_label(label: Option<String>) -> String {
        label.unwrap_or_default()
    }

    fn registry() -> coconsole::FrozenServices {
        let mut services = Services::new();
        services.register(declarations::local::SERVICE).unwrap();
        services.register(declarations::broken::SERVICE).unwrap();
        services.register(declarations::label::SERVICE).unwrap();
        services.freeze()
    }

    let app = Application::new("tool")
        .services(registry())
        .root(show::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "7:true");
    assert_eq!(READER_BUILDS.load(Ordering::SeqCst), 1);

    // A usage error binds before any service constructor runs.
    let app = Application::new("tool")
        .services(registry())
        .root(fragility::COMMAND)
        .unwrap();
    assert_eq!(
        execute_root(&app, None, ["tool"]).unwrap_err().exit_code(),
        2
    );
    assert_eq!(BROKEN_BUILDS.load(Ordering::SeqCst), 0);
    let err = execute_root(&app, None, ["tool", "x"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.message().contains("boom-constructor"), "{err}");
    assert_eq!(BROKEN_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 1);

    let app = Application::new("tool")
        .services(registry())
        .root(with_label::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "present");

    // An unregistered trait key is absent even when a registry is supplied.
    let app = Application::new("tool")
        .services(registry())
        .root(optional_reader_only::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "true");

    // No registry: optional resolves as absent, required fails before the handler.
    let app = Application::new("tool")
        .root(optional_only::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "true");

    let app = Application::new("tool")
        .root(optional_reader_only::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "true");

    let app = Application::new("tool").root(show::COMMAND).unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains("no frozen service registry"),
        "{err}"
    );
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn fallible_custom_errors_surface_before_handler_effects() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static BROKEN_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static MID_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static APPDEP_BUILDS: AtomicUsize = AtomicUsize::new(0);

        #[derive(Debug)]
        pub struct Kaput;

        impl core::fmt::Display for Kaput {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("kaput-42")
            }
        }

        impl std::error::Error for Kaput {}

        pub struct BrokenThing;
        pub struct Leaf;
        pub struct Repo;
        pub struct Appdep;

        #[service]
        pub fn broken_thing() -> Result<BrokenThing, Kaput> {
            BROKEN_BUILDS.fetch_add(1, Ordering::SeqCst);
            Err(Kaput)
        }

        #[service]
        pub fn leaf_cfg() -> Leaf {
            Leaf
        }

        #[service]
        pub fn mid_repo(leaf_cfg: Leaf) -> Result<Repo, Kaput> {
            let _ = leaf_cfg;
            MID_BUILDS.fetch_add(1, Ordering::SeqCst);
            Err(Kaput)
        }

        #[service]
        pub fn appdep(mid_repo: Repo) -> Appdep {
            let _ = mid_repo;
            APPDEP_BUILDS.fetch_add(1, Ordering::SeqCst);
            Appdep
        }
    }

    use declarations::{APPDEP_BUILDS, BROKEN_BUILDS, MID_BUILDS};

    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn fragility(#[arg] _label: String, broken_thing: declarations::BrokenThing) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = broken_thing;
        "ran".to_owned()
    }

    #[command]
    fn transitive(appdep: declarations::Appdep) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = appdep;
        "ran".to_owned()
    }

    fn registry() -> coconsole::FrozenServices {
        let mut services = Services::new();
        services
            .register(declarations::broken_thing::SERVICE)
            .unwrap();
        services.register(declarations::leaf_cfg::SERVICE).unwrap();
        services.register(declarations::mid_repo::SERVICE).unwrap();
        services.register(declarations::appdep::SERVICE).unwrap();
        services.freeze()
    }

    // A custom error type keeps its Display message across erased resolution.
    let app = Application::new("tool")
        .services(registry())
        .root(fragility::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool", "x"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.message().contains("kaput-42"), "{err}");
    assert_eq!(BROKEN_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);

    // A fallible transitive dependency is an error, not a panic, and the
    // dependent constructor and handler never run.
    let app = Application::new("tool")
        .services(registry())
        .root(transitive::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.message().contains("kaput-42"), "{err}");
    assert_eq!(MID_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(APPDEP_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn command_constructor_failures_preserve_the_source_chain() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::{service, singleton};

        pub static LEAF_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static MID_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static TOP_BUILDS: AtomicUsize = AtomicUsize::new(0);
        pub static TRAIT_BUILDS: AtomicUsize = AtomicUsize::new(0);

        #[derive(Debug)]
        pub struct RootError;

        impl core::fmt::Display for RootError {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("root boom")
            }
        }

        impl std::error::Error for RootError {}

        #[derive(Debug)]
        pub struct OuterError(pub RootError);

        impl core::fmt::Display for OuterError {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("outer boom")
            }
        }

        impl std::error::Error for OuterError {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&self.0)
            }
        }

        pub trait Read {
            fn value(&self) -> u8;
        }

        pub struct Leaf;
        pub struct Mid;
        pub struct Top;
        pub struct TraitLocal;

        impl Read for TraitLocal {
            fn value(&self) -> u8 {
                7
            }
        }

        #[service]
        pub fn leaf() -> Result<Leaf, OuterError> {
            LEAF_BUILDS.fetch_add(1, Ordering::SeqCst);
            Err(OuterError(RootError))
        }

        #[service]
        pub fn mid(leaf: Leaf) -> Mid {
            MID_BUILDS.fetch_add(1, Ordering::SeqCst);
            let _ = leaf;
            Mid
        }

        #[service]
        pub fn top(mid: Mid) -> Top {
            TOP_BUILDS.fetch_add(1, Ordering::SeqCst);
            let _ = mid;
            Top
        }

        #[singleton(bind(reader = dyn Read))]
        pub fn trait_broken() -> Result<TraitLocal, std::io::Error> {
            TRAIT_BUILDS.fetch_add(1, Ordering::SeqCst);
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "trait root failure",
            ))
        }
    }

    use declarations::{LEAF_BUILDS, MID_BUILDS, TOP_BUILDS, TRAIT_BUILDS};

    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn direct(leaf: declarations::Leaf) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = leaf;
        "ran".to_owned()
    }

    #[command]
    fn transitive(top: declarations::Top) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = top;
        "ran".to_owned()
    }

    #[command]
    fn optional_direct(leaf: Option<declarations::Leaf>) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        format!("{}", leaf.is_none())
    }

    #[command]
    fn trait_fragility(reader: Arc<dyn declarations::Read>) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        format!("{}", reader.value())
    }

    fn registry() -> coconsole::FrozenServices {
        let mut services = Services::new();
        services.register(declarations::leaf::SERVICE).unwrap();
        services.register(declarations::mid::SERVICE).unwrap();
        services.register(declarations::top::SERVICE).unwrap();
        services
            .register(declarations::trait_broken::SERVICE)
            .unwrap();
        services.freeze()
    }

    // Direct: stable message, and the original error (with its nested
    // source) stays inspectable through the command error's chain.
    let app = Application::new("tool")
        .services(registry())
        .root(direct::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert_eq!(err.message(), "service constructor failed: outer boom");
    let outer = find_in_chain::<declarations::OuterError>(&err)
        .expect("command error must retain the constructor error as a source");
    assert!(
        outer
            .source()
            .is_some_and(|root| format!("{root}") == "root boom"),
        "the constructor error's nested source must reach the command boundary"
    );
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);

    // Transitive: dependency attribution stays in the message and the leaf
    // error stays at the end of the chain, before any handler effects.
    let app = Application::new("tool")
        .services(registry())
        .root(transitive::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains("dependency 'mid'")
            && err.message().contains("dependency 'leaf'")
            && err.message().contains("outer boom"),
        "transitive command message must keep the path, got {}",
        err.message()
    );
    assert!(
        find_in_chain::<declarations::OuterError>(&err).is_some(),
        "transitive command error must retain the leaf error"
    );
    assert!(
        find_in_chain::<declarations::RootError>(&err).is_some(),
        "transitive command error must retain the root cause"
    );
    assert_eq!(MID_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(TOP_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);

    // Optional injection: a registered failing dependency is an error
    // (never `None`) and keeps its source at the command boundary.
    let app = Application::new("tool")
        .services(registry())
        .root(optional_direct::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        find_in_chain::<declarations::OuterError>(&err).is_some(),
        "optional command error must retain the constructor error"
    );
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);

    // Trait binding: the shared singleton's failure also reaches the
    // command boundary with its original cause.
    let app = Application::new("tool")
        .services(registry())
        .root(trait_fragility::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains("trait root failure"),
        "trait failure message must stay stable, got {}",
        err.message()
    );
    let cause = find_in_chain::<std::io::Error>(&err)
        .expect("trait command error must retain the original io error");
    assert_eq!(cause.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(TRAIT_BUILDS.load(Ordering::SeqCst), 1);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(LEAF_BUILDS.load(Ordering::SeqCst), 3);
}

#[test]
fn dependency_named_services_does_not_shadow_the_registry() {
    mod declarations {
        use coconsole::service;

        pub struct RegistrySvc(pub u32);
        pub struct UsesRegistry(pub u32);

        #[service]
        pub fn services() -> RegistrySvc {
            RegistrySvc(4)
        }

        #[service]
        pub fn uses_registry(services: RegistrySvc) -> UsesRegistry {
            UsesRegistry(services.0 + 1)
        }
    }

    #[command]
    fn show(uses_registry: declarations::UsesRegistry) -> String {
        format!("{}", uses_registry.0)
    }

    let mut services = Services::new();
    services.register(declarations::services::SERVICE).unwrap();
    services
        .register(declarations::uses_registry::SERVICE)
        .unwrap();
    let registry = services.freeze();

    let typed = registry
        .resolve_transient::<declarations::UsesRegistry, coconsole::__internal::TypedServiceInvoker<
            declarations::UsesRegistry,
            std::convert::Infallible,
        >>(declarations::uses_registry::SERVICE.identity())
        .expect("typed wrapper resolves a dependency named services");
    assert_eq!(typed.0, 5);

    let app = Application::new("tool")
        .services(registry)
        .root(show::COMMAND)
        .unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result")
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "5");
}

#[test]
fn sync_path_rejects_async_dependencies_and_async_handlers_without_polling() {
    mod declarations {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use coconsole::service;

        pub static SLOW_BUILDS: AtomicUsize = AtomicUsize::new(0);

        pub struct Slow;

        #[service]
        pub async fn slow() -> Slow {
            SLOW_BUILDS.fetch_add(1, Ordering::SeqCst);
            Slow
        }
    }

    use declarations::SLOW_BUILDS;

    static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);

    #[command]
    fn wants_slow(slow: declarations::Slow) -> String {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = slow;
        "ran".to_owned()
    }

    #[command]
    async fn deferred(slow: declarations::Slow) {
        HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
        let _ = slow;
    }

    let mut services = Services::new();
    services.register(declarations::slow::SERVICE).unwrap();
    let registry = services.freeze();

    let app = Application::new("tool")
        .services(registry)
        .root(wants_slow::COMMAND)
        .unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(
        err.message().contains("wants_slow -> slow"),
        "diagnostics identify the handler and dependency path: {err}"
    );

    // The async handler is valid work for the async path (see
    // async_execution.rs); the sync executor rejects it without polling.
    let app = Application::new("tool").root(deferred::COMMAND).unwrap();
    let err = execute_root(&app, None, ["tool"]).unwrap_err();
    assert_eq!(err.exit_code(), 1);

    assert_eq!(SLOW_BUILDS.load(Ordering::SeqCst), 0);
    assert_eq!(HANDLER_CALLS.load(Ordering::SeqCst), 0);
}
