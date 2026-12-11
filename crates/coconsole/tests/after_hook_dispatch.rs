//! After-hook dispatch: reverse registration order after the
//! handler outcome exists, for successful and failed handlers alike, on the
//! sync and async paths, without replacing the primary outcome. Exercised
//! end-to-end through composed applications and the nested executors.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use coconsole::Hooks;
use coconsole_test_support::complete;

mod common;
use common::{
    async_failing_leaf, async_leaf, exec_nested_async, exec_nested_sync, exec_root_async,
    exec_root_sync, record, registry, returned, returned_result, sync_failing_leaf,
    sync_injected_leaf, sync_leaf, take_calls,
};

mod hooks {
    use coconsole::{CommandError, after, before};

    use super::record;

    #[before]
    pub fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("before hook failed"))
    }

    #[after]
    pub fn after_a() -> Result<(), CommandError> {
        record("after_a");
        Ok(())
    }

    #[after]
    pub fn after_b(config: String) -> Result<(), CommandError> {
        record(format!("after_b:{config}"));
        Ok(())
    }

    #[after]
    pub fn after_c() -> Result<(), CommandError> {
        record("after_c");
        Ok(())
    }

    #[after]
    pub async fn async_after_a() -> Result<(), CommandError> {
        record("async_after_a");
        Ok(())
    }

    #[after]
    pub async fn async_after_b() -> Result<(), CommandError> {
        record("async_after_b");
        Ok(())
    }

    #[after]
    pub fn failing_after() -> Result<(), CommandError> {
        record("failing_after");
        Err(CommandError::general("after hook failed"))
    }

    #[after]
    pub async fn failing_async_after() -> Result<(), CommandError> {
        record("failing_async_after");
        Err(CommandError::invalid_usage("async after hook failed"))
    }
}

#[test]
fn after_hook_dispatch_contract() {
    let _guard = common::lock_serial();
    // A. Sync success: handler first, then after hooks in reverse
    // registration order, with service injection into the sync after hook.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_b::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "after_c", "after_b:ready", "after_a"]
    );

    // B. Failed handler (boxed command-result failure): after hooks still
    // run in reverse order and the primary failure is preserved verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_failing_leaf::COMMAND).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "after_c", "after_a"]);

    // C. Adapter failure before the handler body (missing registry): the
    // outcome exists as the primary failure, after hooks still observe it
    // in reverse order, and the handler body never ran.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_injected_leaf::COMMAND).unwrap_err();
    assert!(
        error.message().contains("no frozen service registry"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["after_c", "after_a"]);

    // D. A failing after hook neither replaces a successful primary result
    // nor skips the remaining after hooks (registration order a, failing,
    // c runs c, failing, a).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::failing_after::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "after_c", "failing_after", "after_a"]
    );

    // E. Failed handler plus failing after hook: the handler failure stays
    // primary (kind/message/exit code verbatim).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_after::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_failing_leaf::COMMAND).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "after_a", "failing_after"]);

    // F. Async success with mixed hook modes in reverse order, handler
    // async: registration async_a, sync_a, async_b runs async_b, sync_a,
    // async_a after the handler.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::async_after_b::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(
        take_calls(),
        ["handler", "async_after_b", "after_a", "async_after_a"]
    );

    // G. Async failed handler: after hooks run in reverse order and the
    // primary failure is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_failing_leaf::COMMAND)).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "async handler failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["handler", "after_a", "async_after_a"]);

    // H. Async path with a failing async after hook: remaining hooks still
    // run in reverse order and the successful primary result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::failing_async_after::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(take_calls(), ["handler", "failing_async_after", "after_a"]);

    // I. The sync path never polls an async after hook: sync hooks still
    // run in reverse order around the skipped entry and the primary
    // result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "after_c", "after_a"]);

    // J. A failed before hook prevents the handler, so no handler outcome
    // exists and no after hooks run; the before failure stays primary.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::after_a::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(take_calls(), ["failing_before"]);

    // L. Nested executors receive the same set and reverse-order contract.

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::after_c::HOOK);
    })
    .unwrap();
    let outcome = exec_nested_sync(None, set, sync_leaf::COMMAND, &["tool", "sync-leaf"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "after_c", "after_a"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_after_a::HOOK);
        hooks.register(hooks::after_a::HOOK);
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
    assert_eq!(take_calls(), ["handler", "after_a", "async_after_a"]);
}

mod regressions {

    use coconsole::__internal::execute_root_async;
    use coconsole::{Application, FrozenServices, Hooks, Services, command};
    use coconsole_test_support::complete;

    use crate::common::{record, returned, take_calls};

    mod hook_fns {
        use super::record;
        use coconsole::{CommandError, after, service};

        #[service]
        pub fn token() -> String {
            "tok".to_string()
        }

        #[after]
        pub async fn async_after() -> Result<(), CommandError> {
            record("async_after");
            Ok(())
        }

        #[after]
        pub async fn async_with_token(token: String) -> Result<(), CommandError> {
            record(format!("async_token:{token}"));
            Ok(())
        }

        #[after]
        pub async fn async_fail() -> Result<(), CommandError> {
            record("async_fail");
            Err(CommandError::invalid_usage("async after boom"))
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
    fn async_after_hook_dispatch_regressions() {
        let _guard = crate::common::lock_serial();
        // Failure first in reverse execution order (registered last): the
        // remaining after hook still runs and the primary result is preserved.
        let set = Hooks::compose(|hooks| {
            hooks.register(hook_fns::async_after::HOOK);
            hooks.register(hook_fns::async_fail::HOOK);
        })
        .unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
        assert_eq!(returned(outcome), "async-out");
        assert_eq!(take_calls(), ["handler", "async_fail", "async_after"]);

        // Failure last in reverse execution order (registered first): every
        // earlier-executing hook ran and the primary result is preserved.
        let set = Hooks::compose(|hooks| {
            hooks.register(hook_fns::async_fail::HOOK);
            hooks.register(hook_fns::async_after::HOOK);
        })
        .unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        let outcome = complete(execute_root_async(&app, None, ["tool"])).unwrap();
        assert_eq!(returned(outcome), "async-out");
        assert_eq!(take_calls(), ["handler", "async_after", "async_fail"]);

        // Injected parameters resolve into an awaited async after hook.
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
        assert_eq!(take_calls(), ["handler", "async_token:tok"]);
    }
}

mod probes {

    #[cfg(feature = "tokio")]
    use coconsole::__internal::{TokioFlavor, execute_nested_tokio};
    use coconsole::__internal::{execute_nested, execute_nested_async, execute_root};
    use coconsole::{Application, Commands, Hooks, command};
    use coconsole_test_support::complete;

    use crate::common::{exec_root_async, exec_root_sync, record, returned, take_calls};

    mod hooks {
        use coconsole::{CommandError, after, before, finally};

        use super::record;

        #[before]
        pub fn pass_a() -> Result<(), CommandError> {
            record("before_a");
            Ok(())
        }

        #[before]
        pub fn pass_b() -> Result<(), CommandError> {
            record("before_b");
            Ok(())
        }

        #[before]
        pub async fn failing_async() -> Result<(), CommandError> {
            record("failing_async_before");
            Err(CommandError::invalid_usage("async before boom"))
        }

        #[after]
        pub fn after_a() -> Result<(), CommandError> {
            record("after_a");
            Ok(())
        }

        #[after]
        pub fn after_b() -> Result<(), CommandError> {
            record("after_b");
            Ok(())
        }

        #[after]
        pub async fn after_async() -> Result<(), CommandError> {
            record("after_async");
            Ok(())
        }

        #[finally]
        pub fn cleanup() -> Result<(), CommandError> {
            record("finally");
            Ok(())
        }
    }

    #[command]
    fn sync_leaf() -> String {
        record("handler");
        "sync-result".to_string()
    }

    #[command]
    async fn async_leaf() -> String {
        record("handler");
        "async-result".to_string()
    }

    #[test]
    fn verifier_after_hook_probes() {
        let _guard = crate::common::lock_serial();
        // A. Empty hook set: handler unchanged.
        let set = Hooks::compose(|_| {}).unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(take_calls(), ["handler"]);

        // B. Finally-only set: the finally hook runs after the handler (#208).
        let set = Hooks::compose(|hooks| hooks.register(hooks::cleanup::HOOK)).unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(take_calls(), ["handler", "finally"]);

        // C. Single after hook.
        let set = Hooks::compose(|hooks| hooks.register(hooks::after_a::HOOK)).unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(take_calls(), ["handler", "after_a"]);

        // D. Interleaved kinds: before hooks keep registration order, after hooks
        // reverse among themselves, and the finally hook runs last (#208).
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::pass_a::HOOK);
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::cleanup::HOOK);
            hooks.register(hooks::after_b::HOOK);
            hooks.register(hooks::pass_b::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(
            take_calls(),
            [
                "before_a", "before_b", "handler", "after_b", "after_a", "finally"
            ]
        );

        // E. Async before failure on the async path: no handler outcome, so no
        // after hooks; the before error stays primary.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::failing_async::HOOK);
        })
        .unwrap();
        let error = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap_err();
        assert_eq!(error.message(), "async before boom");
        assert_eq!(error.exit_code(), 2);
        assert_eq!(take_calls(), ["failing_async_before"]);

        // F. Parser error: no handler outcome, so no after hooks.
        let set = Hooks::compose(|hooks| hooks.register(hooks::after_a::HOOK)).unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(sync_leaf::COMMAND)
            .unwrap();
        let error = execute_root(&app, None, ["tool", "--unknown"]).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert!(
            error.message().contains("--unknown"),
            "unexpected: {}",
            error.message()
        );
        assert_eq!(take_calls(), Vec::<String>::new());

        // G. Sync path with only an async after hook: it is never polled (its body
        // would record on first poll) and the primary result is preserved.
        let set = Hooks::compose(|hooks| hooks.register(hooks::after_async::HOOK)).unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(take_calls(), ["handler"]);

        // H. Async entry point with a synchronous handler: after hooks still run in
        // reverse order with mixed modes.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::after_async::HOOK);
            hooks.register(hooks::after_b::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(complete(exec_root_async(None, set, sync_leaf::COMMAND)).unwrap()),
            "sync-result"
        );
        assert_eq!(
            take_calls(),
            ["handler", "after_b", "after_async", "after_a"]
        );

        // I. Nested executors: reverse order with an interleaved set.
        let commands = Commands::compose(|commands| {
            commands.register(sync_leaf::COMMAND);
            commands.register(async_leaf::COMMAND);
        })
        .unwrap();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::cleanup::HOOK);
            hooks.register(hooks::after_b::HOOK);
        })
        .unwrap();
        let outcome = execute_nested(
            "tool",
            &commands,
            &[],
            None,
            Some(&set),
            None,
            ["tool", "sync-leaf"],
        )
        .unwrap();
        assert_eq!(returned(outcome), "sync-result");
        assert_eq!(take_calls(), ["handler", "after_b", "after_a", "finally"]);
        let outcome = complete(execute_nested_async(
            "tool",
            &commands,
            &[],
            None,
            Some(&set),
            None,
            ["tool", "async-leaf"],
        ))
        .unwrap();
        assert_eq!(returned(outcome), "async-result");
        assert_eq!(take_calls(), ["handler", "after_b", "after_a", "finally"]);

        // J. Nested Tokio executor: same reverse-order contract (#207 gap).
        #[cfg(feature = "tokio")]
        {
            let set = Hooks::compose(|hooks| {
                hooks.register(hooks::after_a::HOOK);
                hooks.register(hooks::after_async::HOOK);
                hooks.register(hooks::after_b::HOOK);
            })
            .unwrap();
            let outcome = execute_nested_tokio(
                "tool",
                &commands,
                &[],
                None,
                Some(&set),
                None,
                TokioFlavor::CurrentThread,
                ["tool", "sync-leaf"],
            )
            .unwrap();
            assert_eq!(returned(outcome), "sync-result");
            assert_eq!(
                take_calls(),
                ["handler", "after_b", "after_async", "after_a"]
            );
        }
    }
}
