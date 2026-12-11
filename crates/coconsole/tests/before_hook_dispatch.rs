//! Before-hook dispatch: registration order, failure at each hook
//! position, handler boundary, and the sync/async mode contract, exercised
//! end-to-end through composed applications and the nested executors.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use coconsole::Hooks;
use coconsole_test_support::complete;

mod common;
use common::{
    async_leaf, exec_nested_async, exec_nested_sync, exec_root_async, exec_root_sync, record,
    registry, returned, sync_leaf, take_calls,
};

mod hooks {
    use coconsole::{CommandError, after, before, finally};

    use super::record;

    #[before]
    pub fn sync_ok_a() -> Result<(), CommandError> {
        record("sync_a");
        Ok(())
    }

    #[before]
    pub fn sync_ok_b(config: String) -> Result<(), CommandError> {
        record(format!("sync_b:{config}"));
        Ok(())
    }

    #[before]
    pub async fn async_ok_a() -> Result<(), CommandError> {
        record("async_a");
        Ok(())
    }

    #[before]
    pub async fn async_ok_b() -> Result<(), CommandError> {
        record("async_b");
        Ok(())
    }

    #[before]
    pub fn failing() -> Result<(), CommandError> {
        record("failing");
        Err(CommandError::general("before hook failed"))
    }

    #[before]
    pub async fn failing_async() -> Result<(), CommandError> {
        record("failing_async");
        Err(CommandError::invalid_usage("async before hook failed"))
    }

    #[after]
    pub fn observe() -> Result<(), CommandError> {
        record("after");
        Ok(())
    }

    #[finally]
    pub fn cleanup() -> Result<(), CommandError> {
        record("finally");
        Ok(())
    }
}

#[test]
fn before_hook_dispatch_contract() {
    let _guard = common::lock_serial();
    // A. Sync success: registration order, service injection, handler last;
    // the registered after hook runs after the handler (#207) and the
    // registered finally hook finalizes last (#208).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::observe::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
        hooks.register(hooks::cleanup::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["sync_a", "sync_b:ready", "handler", "after", "finally"]
    );

    // B. Failure at the first position: later hooks and the handler never run,
    // and the hook error is the primary failure verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["failing"]);

    // C. Failure at a middle position.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::failing::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["sync_a", "failing"]);

    // D. Failure at the last position: every earlier hook ran, handler did not.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["sync_a", "sync_b:ready", "failing"]);

    // E. Async success with mixed hook modes beats ordering, handler async.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::async_ok_b::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["async_a", "sync_a", "async_b", "handler"]);

    // F. Async failure at a middle position preserves kind/message verbatim
    // (invalid_usage) and stops later hooks and the handler.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::failing_async::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let error = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap_err();
    assert_eq!(error.message(), "async before hook failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["async_a", "failing_async"]);

    // G. The sync path never polls an async before hook: earlier sync hooks
    // run, the async hook is rejected by name, handler does not run.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::async_ok_a::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert!(
        error.message().contains("async_ok_a"),
        "unexpected error: {}",
        error.message()
    );
    assert!(
        error.message().contains("synchronous"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["sync_a"]);

    // G2. Async before hook first on the sync path: nothing runs at all.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert!(error.message().contains("async_ok_a"));
    assert_eq!(take_calls(), Vec::<String>::new());

    // H. Async entry point with a synchronous handler: the async before hook
    // is polled and the sync hooks/handler run inline, same contract.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, sync_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["async_a", "sync_a", "handler"]);

    // J. Nested executors receive the same set and contract.

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::sync_ok_b::HOOK);
    })
    .unwrap();
    let outcome = exec_nested_sync(
        Some(registry()),
        set,
        sync_leaf::COMMAND,
        &["tool", "sync-leaf"],
    )
    .unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["sync_a", "sync_b:ready", "handler"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_ok_a::HOOK);
        hooks.register(hooks::sync_ok_a::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_nested_async(
        None,
        set,
        async_leaf::COMMAND,
        &["tool", "async-leaf"],
    ))
    .unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["async_a", "sync_a", "handler"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::sync_ok_a::HOOK);
        hooks.register(hooks::failing::HOOK);
    })
    .unwrap();
    let error =
        exec_nested_sync(None, set, sync_leaf::COMMAND, &["tool", "sync-leaf"]).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["sync_a", "failing"]);
}

mod regressions {

    use coconsole::__internal::execute_root_async;
    use coconsole::{Application, FrozenServices, Hooks, Services, command};
    use coconsole_test_support::complete;

    use crate::common::{record, returned, take_calls};

    mod hook_fns {
        use super::record;
        use coconsole::{CommandError, before, service};

        #[service]
        pub fn token() -> String {
            "tok".to_string()
        }

        #[before]
        pub fn first() -> Result<(), CommandError> {
            record("first");
            Ok(())
        }

        #[before]
        pub async fn async_first() -> Result<(), CommandError> {
            record("async_first");
            Ok(())
        }

        #[before]
        pub async fn async_with_token(token: String) -> Result<(), CommandError> {
            record(format!("async_token:{token}"));
            Ok(())
        }

        #[before]
        pub async fn async_fail() -> Result<(), CommandError> {
            record("async_fail");
            Err(CommandError::invalid_usage("async boom"))
        }
    }

    #[command]
    async fn async_leaf() -> String {
        record("handler");
        "async-out".to_string()
    }

    fn registry() -> FrozenServices {
        let mut services = Services::new();
        services.register(hook_fns::token::SERVICE).unwrap();
        services.freeze()
    }

    #[test]
    fn async_before_hook_dispatch_regressions() {
        let _guard = crate::common::lock_serial();
        // Failure at the first async position: nothing else runs.
        let set = Hooks::compose(|hooks| {
            hooks.register(hook_fns::async_fail::HOOK);
            hooks.register(hook_fns::async_first::HOOK);
        })
        .unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        let error = complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
        assert_eq!(error.message(), "async boom");
        assert_eq!(error.exit_code(), 2);
        assert_eq!(take_calls(), ["async_fail"]);

        // Failure at the last async position: every earlier hook ran.
        let set = Hooks::compose(|hooks| {
            hooks.register(hook_fns::async_first::HOOK);
            hooks.register(hook_fns::first::HOOK);
            hooks.register(hook_fns::async_fail::HOOK);
        })
        .unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        complete(execute_root_async(&app, None, ["tool"])).unwrap_err();
        assert_eq!(take_calls(), ["async_first", "first", "async_fail"]);

        // Injected parameters resolve into an awaited async before hook.
        let set = Hooks::compose(|hooks| hooks.register(hook_fns::async_with_token::HOOK)).unwrap();
        let app = Application::new("tool")
            .services(registry())
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        assert_eq!(
            returned(complete(execute_root_async(&app, None, ["tool"])).unwrap()),
            "async-out"
        );
        assert_eq!(take_calls(), ["async_token:tok", "handler"]);
    }
}
