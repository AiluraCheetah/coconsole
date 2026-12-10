//! Generated lifecycle hook descriptors consumed through the declarative registry.

use coconsole::__internal::ExecutionMode;
use coconsole::{CancellationToken, HookKind, HookRegistrationError, Hooks, Services};

mod hooks {
    use coconsole::{CommandError, after, before, finally};

    #[before]
    pub fn validate_config(config: String) -> Result<(), CommandError> {
        if config.is_empty() {
            return Err(CommandError::general("empty config"));
        }
        Ok(())
    }

    #[before]
    pub async fn load_state() -> Result<(), CommandError> {
        Ok(())
    }

    #[after]
    pub fn observe_result() -> Result<(), CommandError> {
        Ok(())
    }

    #[after]
    pub async fn audit_result() -> Result<(), CommandError> {
        Ok(())
    }

    #[finally]
    pub fn cleanup() -> Result<(), CommandError> {
        Ok(())
    }

    #[finally]
    pub async fn flush() -> Result<(), CommandError> {
        Ok(())
    }
}

mod duplicate {
    use coconsole::{CommandError, before};

    #[before]
    pub fn validate() -> Result<(), CommandError> {
        Ok(())
    }
}

mod other_duplicate {
    use coconsole::{CommandError, before};

    #[before]
    pub fn validate() -> Result<(), CommandError> {
        Ok(())
    }
}

mod after_validate_config {
    use coconsole::{CommandError, after};

    #[after]
    pub fn validate_config() -> Result<(), CommandError> {
        Ok(())
    }
}

mod records {
    use std::sync::Mutex;

    use coconsole::{CommandError, after, before, finally, service};

    pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    #[service]
    pub fn config() -> String {
        "ready".to_string()
    }

    #[before]
    pub fn record_before(config: String) -> Result<(), CommandError> {
        CALLS.lock().unwrap().push(format!("before:{config}"));
        Ok(())
    }

    #[after]
    pub async fn record_after(config: String) -> Result<(), CommandError> {
        CALLS.lock().unwrap().push(format!("after:{config}"));
        Ok(())
    }

    #[finally]
    pub fn record_finally() -> Result<(), CommandError> {
        CALLS.lock().unwrap().push("finally".to_string());
        Ok(())
    }
}

fn complete<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("hook future must complete immediately"),
    }
}

#[test]
fn six_supported_forms_register_in_order_with_typed_metadata() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::validate_config::HOOK);
        hooks.register(hooks::load_state::HOOK);
        hooks.register(hooks::observe_result::HOOK);
        hooks.register(hooks::audit_result::HOOK);
        hooks.register(hooks::cleanup::HOOK);
        hooks.register(hooks::flush::HOOK);
    })
    .expect("six distinct hooks compose");

    assert_eq!(set.len(), 6);
    assert!(!set.is_empty());

    let entries: Vec<(&str, HookKind, ExecutionMode)> = set
        .entries()
        .iter()
        .map(|entry| (entry.declared_name(), entry.kind(), entry.mode()))
        .collect();
    assert_eq!(
        entries,
        [
            ("validate_config", HookKind::Before, ExecutionMode::Sync),
            ("load_state", HookKind::Before, ExecutionMode::Async),
            ("observe_result", HookKind::After, ExecutionMode::Sync),
            ("audit_result", HookKind::After, ExecutionMode::Async),
            ("cleanup", HookKind::Finally, ExecutionMode::Sync),
            ("flush", HookKind::Finally, ExecutionMode::Async),
        ]
    );

    let before: Vec<&str> = set
        .for_kind(HookKind::Before)
        .map(|e| e.declared_name())
        .collect();
    assert_eq!(before, ["validate_config", "load_state"]);
    let after: Vec<&str> = set
        .for_kind(HookKind::After)
        .map(|e| e.declared_name())
        .collect();
    assert_eq!(after, ["observe_result", "audit_result"]);
    let finally: Vec<&str> = set
        .for_kind(HookKind::Finally)
        .map(|e| e.declared_name())
        .collect();
    assert_eq!(finally, ["cleanup", "flush"]);
}

#[test]
fn conflicting_registration_is_rejected_at_compose() {
    let error = Hooks::compose(|hooks| {
        hooks.register(duplicate::validate::HOOK);
        hooks.register(other_duplicate::validate::HOOK);
    })
    .expect_err("duplicate before hook must be rejected");

    assert_eq!(
        error,
        HookRegistrationError::DuplicateRegistration {
            kind: HookKind::Before,
            name: "validate",
        }
    );
    assert_eq!(
        error.to_string(),
        "duplicate lifecycle hook registration: before hook 'validate' is already registered"
    );
}

#[test]
fn same_name_under_different_kinds_is_not_a_duplicate() {
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::validate_config::HOOK);
        hooks.register(after_validate_config::validate_config::HOOK);
    })
    .expect("same declared name under different kinds composes");
    assert_eq!(set.len(), 2);
    assert_eq!(
        set.for_kind(HookKind::After)
            .next()
            .map(|e| e.declared_name()),
        Some("validate_config")
    );
}

#[test]
fn generated_adapters_are_stored_and_invoke_with_frozen_services() {
    let mut services = Services::new();
    services.register(records::config::SERVICE).unwrap();
    let registry = services.freeze();

    let set = Hooks::compose(|hooks| {
        hooks.register(records::record_before::HOOK);
        hooks.register(records::record_after::HOOK);
        hooks.register(records::record_finally::HOOK);
    })
    .expect("record hooks compose");

    let before = set.for_kind(HookKind::Before).next().unwrap();
    assert!(before.sync_adapter().is_some());
    assert!(before.async_adapter().is_none());
    let after = set.for_kind(HookKind::After).next().unwrap();
    assert!(after.sync_adapter().is_none());
    assert!(after.async_adapter().is_some());
    let finally = set.for_kind(HookKind::Finally).next().unwrap();
    assert!(finally.sync_adapter().is_some());
    assert!(finally.async_adapter().is_none());

    // A required dependency without a registry reports the missing registry.
    let missing = before.sync_adapter().unwrap()(None, CancellationToken::new()).unwrap_err();
    assert!(
        missing.to_string().contains("no frozen service registry"),
        "unexpected error: {missing}"
    );

    before.sync_adapter().unwrap()(Some(&registry), CancellationToken::new()).unwrap();
    complete(after.async_adapter().unwrap()(
        Some(&registry),
        CancellationToken::new(),
    ))
    .unwrap();
    finally.sync_adapter().unwrap()(None, CancellationToken::new()).unwrap();

    let calls = records::CALLS.lock().unwrap().clone();
    assert_eq!(calls, ["before:ready", "after:ready", "finally"]);
}
