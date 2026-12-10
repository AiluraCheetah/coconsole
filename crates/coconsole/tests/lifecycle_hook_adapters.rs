//! Adversarial adapter probes for #205: every kind×mode slot invoked through
//! the registry, registry-only resolution (identity, optional, sync precheck,
//! trait binding), and ExecutionContext explicitly not injected.

use std::sync::Mutex;

use coconsole::__internal::ExecutionMode;
use coconsole::{
    CancellationToken, CommandError, HookKind, Hooks, Services, after, before, finally, service,
    singleton,
};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
}

fn complete<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("probe future must complete immediately"),
    }
}

mod modes {
    use super::*;
    #[before]
    pub fn before_sync() -> Result<(), CommandError> {
        record("before_sync");
        Ok(())
    }
    #[before]
    pub async fn before_async() -> Result<(), CommandError> {
        record("before_async");
        Ok(())
    }
    #[after]
    pub fn after_sync() -> Result<(), CommandError> {
        record("after_sync");
        Ok(())
    }
    #[after]
    pub async fn after_async() -> Result<(), CommandError> {
        record("after_async");
        Ok(())
    }
    #[finally]
    pub fn finally_sync() -> Result<(), CommandError> {
        record("finally_sync");
        Ok(())
    }
    #[finally]
    pub async fn finally_async() -> Result<(), CommandError> {
        record("finally_async");
        Ok(())
    }
}

mod deps {
    use super::*;
    #[service]
    pub fn config() -> String {
        "ready".to_string()
    }
    #[service]
    pub async fn async_number() -> u8 {
        7
    }

    #[before]
    pub fn needs_config(config: String) -> Result<(), CommandError> {
        record(format!("needs_config:{config}"));
        Ok(())
    }
    #[before]
    pub fn needs_cfg(cfg: String) -> Result<(), CommandError> {
        record(format!("needs_cfg:{cfg}"));
        Ok(())
    }
    #[before]
    pub fn mismatched(config: u32) -> Result<(), CommandError> {
        record(format!("mismatched:{config}"));
        Ok(())
    }
    #[before]
    pub fn optional(config: Option<String>) -> Result<(), CommandError> {
        record(format!("optional:{config:?}"));
        Ok(())
    }
    #[before]
    pub fn needs_async_number(async_number: u8) -> Result<(), CommandError> {
        record(format!("sync_num:{async_number}"));
        Ok(())
    }
    #[after]
    pub async fn awaits_async_number(async_number: u8) -> Result<(), CommandError> {
        record(format!("async_num:{async_number}"));
        Ok(())
    }
    #[before]
    pub fn context_param(context: coconsole::ExecutionContext) -> Result<(), CommandError> {
        let _ = context;
        record("context_param");
        Ok(())
    }
}

// The spelled `Arc<dyn Greeter>` types below are load-bearing: dependency
// classification reads the written form, so no alias can replace them.
#[allow(clippy::type_complexity)]
mod traits {
    use super::*;
    use std::sync::Arc;

    pub trait Greeter: Send + Sync {
        fn greet(&self) -> String;
    }
    pub struct English;
    impl Greeter for English {
        fn greet(&self) -> String {
            "hello".to_string()
        }
    }

    #[singleton(bind(reader = dyn Greeter))]
    pub fn english() -> English {
        English
    }

    #[before]
    pub fn greet_sync(reader: Arc<dyn Greeter>) -> Result<(), CommandError> {
        record(format!("greet_sync:{}", reader.greet()));
        Ok(())
    }
    #[after]
    pub async fn greet_async(reader: Arc<dyn Greeter>) -> Result<(), CommandError> {
        record(format!("greet_async:{}", reader.greet()));
        Ok(())
    }
    #[finally]
    pub fn greet_optional(reader: Option<Arc<dyn Greeter>>) -> Result<(), CommandError> {
        record(format!(
            "greet_optional:{:?}",
            reader.as_ref().map(|value| value.greet())
        ));
        Ok(())
    }
}

#[test]
fn adapter_resolution_contract() {
    // 1. Exactly one adapter slot per declared mode, for every kind.
    let set = Hooks::compose(|hooks| {
        hooks.register(modes::before_sync::HOOK);
        hooks.register(modes::before_async::HOOK);
        hooks.register(modes::after_sync::HOOK);
        hooks.register(modes::after_async::HOOK);
        hooks.register(modes::finally_sync::HOOK);
        hooks.register(modes::finally_async::HOOK);
    })
    .expect("modes compose");
    let expected = [
        (HookKind::Before, ExecutionMode::Sync),
        (HookKind::Before, ExecutionMode::Async),
        (HookKind::After, ExecutionMode::Sync),
        (HookKind::After, ExecutionMode::Async),
        (HookKind::Finally, ExecutionMode::Sync),
        (HookKind::Finally, ExecutionMode::Async),
    ];
    for (entry, (kind, mode)) in set.entries().iter().zip(expected) {
        assert_eq!(entry.kind(), kind);
        assert_eq!(entry.mode(), mode);
        let _clone = entry.clone();
        match mode {
            ExecutionMode::Sync => {
                assert!(entry.sync_adapter().is_some(), "{}", entry.declared_name());
                assert!(entry.async_adapter().is_none(), "{}", entry.declared_name());
                entry.sync_adapter().unwrap()(None, CancellationToken::new()).unwrap();
            }
            ExecutionMode::Async => {
                assert!(entry.sync_adapter().is_none(), "{}", entry.declared_name());
                assert!(entry.async_adapter().is_some(), "{}", entry.declared_name());
                complete(entry.async_adapter().unwrap()(
                    None,
                    CancellationToken::new(),
                ))
                .unwrap();
            }
        }
    }
    assert_eq!(set.for_kind(HookKind::Before).count(), 2);
    assert_eq!(set.for_kind(HookKind::After).count(), 2);
    assert_eq!(set.for_kind(HookKind::Finally).count(), 2);
    assert_eq!(
        take_calls(),
        [
            "before_sync",
            "before_async",
            "after_sync",
            "after_async",
            "finally_sync",
            "finally_async"
        ]
    );

    // 2. Required dependency: missing registry, name identity, type identity.
    let mut services = Services::new();
    services.register(deps::config::SERVICE).unwrap();
    services.register(deps::async_number::SERVICE).unwrap();
    let registry = services.freeze();

    let set = Hooks::compose(|hooks| hooks.register(deps::needs_config::HOOK)).unwrap();
    let adapter = set.entries()[0].sync_adapter().unwrap();
    let error = adapter(None, CancellationToken::new()).unwrap_err();
    assert!(
        error.to_string().contains("no frozen service registry"),
        "{error}"
    );
    adapter(Some(&registry), CancellationToken::new()).unwrap();
    assert_eq!(take_calls(), ["needs_config:ready"]);

    let set = Hooks::compose(|hooks| hooks.register(deps::needs_cfg::HOOK)).unwrap();
    let error = set.entries()[0].sync_adapter().unwrap()(Some(&registry), CancellationToken::new())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("service 'cfg' is not registered"),
        "{error}"
    );

    let set = Hooks::compose(|hooks| hooks.register(deps::mismatched::HOOK)).unwrap();
    let error = set.entries()[0].sync_adapter().unwrap()(Some(&registry), CancellationToken::new())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("service 'config' does not match the requested type"),
        "{error}"
    );

    // 3. Optional dependency: None without registry and without registration.
    let set = Hooks::compose(|hooks| hooks.register(deps::optional::HOOK)).unwrap();
    let adapter = set.entries()[0].sync_adapter().unwrap();
    adapter(None, CancellationToken::new()).unwrap();
    let empty = Services::new().freeze();
    adapter(Some(&empty), CancellationToken::new()).unwrap();
    adapter(Some(&registry), CancellationToken::new()).unwrap();
    assert_eq!(
        take_calls(),
        ["optional:None", "optional:None", "optional:Some(\"ready\")"]
    );

    // 4. Sync hook with an async-only dependency: precheck rejects before
    // construction; without a registry the precheck is skipped.
    let set = Hooks::compose(|hooks| hooks.register(deps::needs_async_number::HOOK)).unwrap();
    let error = set.entries()[0].sync_adapter().unwrap()(Some(&registry), CancellationToken::new())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("synchronous dependency chain is incompatible with async"),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("needs_async_number -> async_number"),
        "{error}"
    );
    let error =
        set.entries()[0].sync_adapter().unwrap()(None, CancellationToken::new()).unwrap_err();
    assert!(
        error.to_string().contains("no frozen service registry"),
        "{error}"
    );

    // 5. Async hook may await the same async dependency.
    let set = Hooks::compose(|hooks| hooks.register(deps::awaits_async_number::HOOK)).unwrap();
    complete(set.entries()[0].async_adapter().unwrap()(
        Some(&registry),
        CancellationToken::new(),
    ))
    .unwrap();
    assert_eq!(take_calls(), ["async_num:7"]);

    // 6. ExecutionContext is not injected: it is an ordinary owned service
    // dependency resolved from the registry by parameter name.
    let set = Hooks::compose(|hooks| hooks.register(deps::context_param::HOOK)).unwrap();
    let adapter = set.entries()[0].sync_adapter().unwrap();
    let error = adapter(None, CancellationToken::new()).unwrap_err();
    assert!(
        error.to_string().contains("no frozen service registry"),
        "{error}"
    );
    let error = adapter(Some(&empty), CancellationToken::new()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("service 'context' is not registered"),
        "{error}"
    );

    // 7. Shared dyn-trait dependency through a singleton binding, sync and async.
    let mut services = Services::new();
    services.register(traits::english::SERVICE).unwrap();
    let registry = services.freeze();
    let set = Hooks::compose(|hooks| {
        hooks.register(traits::greet_sync::HOOK);
        hooks.register(traits::greet_async::HOOK);
        hooks.register(traits::greet_optional::HOOK);
    })
    .unwrap();
    set.entries()[0].sync_adapter().unwrap()(Some(&registry), CancellationToken::new()).unwrap();
    complete(set.entries()[1].async_adapter().unwrap()(
        Some(&registry),
        CancellationToken::new(),
    ))
    .unwrap();
    set.entries()[2].sync_adapter().unwrap()(Some(&registry), CancellationToken::new()).unwrap();
    let empty = Services::new().freeze();
    set.entries()[2].sync_adapter().unwrap()(Some(&empty), CancellationToken::new()).unwrap();
    assert_eq!(
        take_calls(),
        [
            "greet_sync:hello",
            "greet_async:hello",
            "greet_optional:Some(\"hello\")",
            "greet_optional:None"
        ]
    );
}
