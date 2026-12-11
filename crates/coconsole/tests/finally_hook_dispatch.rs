//! Finally-hook dispatch: registered `#[finally]` hooks run in
//! reverse registration order on every initiated lifecycle path — success,
//! handler failure, before-hook failure, and adapter failure — on the sync
//! and async paths, without replacing the primary outcome. Exercised
//! end-to-end through composed applications and the nested executors.
//!
//! One sequential test owns the recording static so scenarios cannot race.

use coconsole::__internal::{SyncOutcome, execute_root, execute_root_async};
use coconsole::{Application, Hooks};
use coconsole_test_support::complete;

mod common;
use common::{
    async_failing_leaf, async_leaf, exec_nested_async, exec_nested_sync, exec_root_async,
    exec_root_sync, record, registry, returned, returned_result, sync_failing_leaf,
    sync_injected_leaf, sync_leaf, take_calls,
};

mod hooks {
    use coconsole::{CommandError, after, before, finally};

    use super::record;

    #[before]
    pub fn failing_before() -> Result<(), CommandError> {
        record("failing_before");
        Err(CommandError::general("before hook failed"))
    }

    #[before]
    pub async fn async_failing_before() -> Result<(), CommandError> {
        record("async_failing_before");
        Err(CommandError::general("async before hook failed"))
    }

    #[before]
    pub async fn async_before_ok() -> Result<(), CommandError> {
        record("async_before_ok");
        Ok(())
    }

    #[after]
    pub fn after_a() -> Result<(), CommandError> {
        record("after_a");
        Ok(())
    }

    #[finally]
    pub fn finally_a() -> Result<(), CommandError> {
        record("finally_a");
        Ok(())
    }

    #[finally]
    pub fn finally_b(config: String) -> Result<(), CommandError> {
        record(format!("finally_b:{config}"));
        Ok(())
    }

    #[finally]
    pub fn finally_c() -> Result<(), CommandError> {
        record("finally_c");
        Ok(())
    }

    #[finally]
    pub async fn async_finally_a() -> Result<(), CommandError> {
        record("async_finally_a");
        Ok(())
    }

    #[finally]
    pub async fn async_finally_b() -> Result<(), CommandError> {
        record("async_finally_b");
        Ok(())
    }

    #[finally]
    pub fn failing_finally() -> Result<(), CommandError> {
        record("failing_finally");
        Err(CommandError::general("finally hook failed"))
    }

    #[finally]
    pub fn failing_finally_2() -> Result<(), CommandError> {
        record("failing_finally_2");
        Err(CommandError::invalid_usage("second finally hook failed"))
    }

    #[finally]
    pub async fn failing_async_finally() -> Result<(), CommandError> {
        record("failing_async_finally");
        Err(CommandError::general("async finally hook failed"))
    }
}

#[test]
fn finally_hook_dispatch_contract() {
    let _guard = common::lock_serial();
    // A. Sync success: handler first, then finally hooks in reverse
    // registration order, with service injection into the sync finalizer.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_b::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        ["handler", "finally_c", "finally_b:ready", "finally_a"]
    );

    // B. Failed handler (boxed command-result failure): finally hooks still
    // run in reverse order and the primary failure is preserved verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_failing_leaf::COMMAND).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "finally_c", "finally_a"]);

    // C. Adapter failure before the handler body (missing registry): the
    // handler body never ran, but the initiated lifecycle still finalizes —
    // after hooks observe the outcome, then finally hooks run in reverse.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_injected_leaf::COMMAND).unwrap_err();
    assert!(
        error.message().contains("no frozen service registry"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["after_a", "finally_c", "finally_a"]);

    // D. Multiple failing finalizers: every finalizer still runs in reverse
    // order and the successful primary result is preserved (retention for
    // the reporting contract is #209).
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::failing_finally::HOOK);
        hooks.register(hooks::failing_finally_2::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(
        take_calls(),
        [
            "handler",
            "finally_c",
            "failing_finally_2",
            "failing_finally",
            "finally_a"
        ]
    );

    // E. Failed handler plus failing finalizer: the handler failure stays
    // primary (kind/message/exit code verbatim) and every finalizer runs.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_finally::HOOK);
        hooks.register(hooks::finally_a::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_failing_leaf::COMMAND).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "handler failed");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(take_calls(), ["handler", "finally_a", "failing_finally"]);

    // F. Async success with mixed finalizer modes in reverse order, handler
    // async: registration async_a, sync_a, async_b runs async_b, sync_a,
    // async_a after the handler.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::async_finally_b::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(
        take_calls(),
        ["handler", "async_finally_b", "finally_a", "async_finally_a"]
    );

    // G. Async failed handler: finally hooks run in reverse order and the
    // primary failure is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_failing_leaf::COMMAND)).unwrap();
    let error = returned_result(outcome).unwrap_err();
    assert_eq!(error.message(), "async handler failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["handler", "finally_a", "async_finally_a"]);

    // H. Async path with failing async and sync finalizers: remaining
    // finalizers still run in reverse order and the successful primary
    // result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::failing_async_finally::HOOK);
        hooks.register(hooks::failing_finally::HOOK);
    })
    .unwrap();
    let outcome = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap();
    assert_eq!(returned(outcome), "async-result");
    assert_eq!(
        take_calls(),
        [
            "handler",
            "failing_finally",
            "failing_async_finally",
            "finally_a"
        ]
    );

    // I. The sync path never polls an async finalizer: sync finalizers
    // still run in reverse order around the skipped entry and the primary
    // result is preserved.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let outcome = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "finally_c", "finally_a"]);

    // J. Sync before-hook failure: the handler and after hooks never run,
    // the finally hooks still finalize in reverse order, and the before
    // failure stays primary verbatim.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::failing_before::HOOK);
        hooks.register(hooks::after_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert_eq!(error.message(), "before hook failed");
    assert_eq!(error.exit_code(), 1);
    assert_eq!(take_calls(), ["failing_before", "finally_c", "finally_a"]);

    // K. Async before-hook failure on the async path: same finalization,
    // mixed finalizer modes in reverse order.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_failing_before::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::async_finally_a::HOOK);
    })
    .unwrap();
    let error = complete(exec_root_async(None, set, async_leaf::COMMAND)).unwrap_err();
    assert_eq!(error.message(), "async before hook failed");
    assert_eq!(
        take_calls(),
        ["async_failing_before", "async_finally_a", "finally_a"]
    );

    // L. An asynchronous before hook is rejected unpolled on the sync path;
    // that rejection is a before-hook failure, so sync finalizers still run.
    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_before_ok::HOOK);
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
    assert!(
        error
            .message()
            .contains("asynchronous before hook 'async_before_ok'"),
        "unexpected error: {}",
        error.message()
    );
    assert_eq!(take_calls(), ["finally_c", "finally_a"]);

    // M. Help and version stay display-only on both paths: no finally hooks.
    let set = Hooks::compose(|hooks| hooks.register(hooks::finally_a::HOOK)).unwrap();
    let app = Application::new("tool")
        .version("1.0")
        .hooks(set)
        .root(sync_leaf::COMMAND)
        .unwrap();
    let help = execute_root(&app, Some("1.0"), ["tool", "--help"]).unwrap();
    assert!(matches!(help, SyncOutcome::Display(_)));
    let outcome = complete(execute_root_async(&app, Some("1.0"), ["tool", "--help"])).unwrap();
    assert!(matches!(outcome, SyncOutcome::Display(_)));
    let version = execute_root(&app, Some("1.0"), ["tool", "--version"]).unwrap();
    assert!(matches!(version, SyncOutcome::Display(text) if text.contains("1.0")));
    assert_eq!(take_calls(), Vec::<String>::new());

    // N. Nested executors receive the same set and reverse-order contract.

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::finally_a::HOOK);
        hooks.register(hooks::finally_c::HOOK);
    })
    .unwrap();
    let outcome = exec_nested_sync(None, set, sync_leaf::COMMAND, &["tool", "sync-leaf"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler", "finally_c", "finally_a"]);

    let set = Hooks::compose(|hooks| {
        hooks.register(hooks::async_finally_a::HOOK);
        hooks.register(hooks::finally_a::HOOK);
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
    assert_eq!(take_calls(), ["handler", "finally_a", "async_finally_a"]);

    // O. No hooks supplied: the handler runs exactly as before.
    let app = Application::new("tool").root(sync_leaf::COMMAND).unwrap();
    let outcome = execute_root(&app, None, ["tool"]).unwrap();
    assert_eq!(returned(outcome), "sync-result");
    assert_eq!(take_calls(), ["handler"]);
}

mod probes {

    use std::cell::RefCell;

    use coconsole::__internal::{
        SyncOutcome, execute_nested_async, execute_root, execute_root_async,
    };
    use coconsole::{
        Application, CommandError, Commands, FrozenServices, Hooks, Services, command,
    };
    use coconsole_test_support::complete;

    thread_local! {
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn record(value: impl Into<String>) {
        CALLS.with(|calls| calls.borrow_mut().push(value.into()));
    }

    fn take_calls() -> Vec<String> {
        CALLS.with(|calls| core::mem::take(&mut *calls.borrow_mut()))
    }

    use crate::common::{exec_root_async, exec_root_sync, returned, returned_result};

    mod hooks {
        use coconsole::{CommandError, after, before, finally, service};

        use super::record;

        #[service]
        pub fn token() -> String {
            "tok".to_string()
        }

        #[before]
        pub fn before_ok() -> Result<(), CommandError> {
            record("before_ok");
            Ok(())
        }

        #[before]
        pub fn before_fail() -> Result<(), CommandError> {
            record("before_fail");
            Err(CommandError::general("before boom"))
        }

        #[before]
        pub async fn async_before() -> Result<(), CommandError> {
            record("async_before");
            Ok(())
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

        #[finally]
        pub fn fin_a() -> Result<(), CommandError> {
            record("fin_a");
            Ok(())
        }

        #[finally]
        pub fn fin_b() -> Result<(), CommandError> {
            record("fin_b");
            Ok(())
        }

        #[finally]
        pub fn fin_fail() -> Result<(), CommandError> {
            record("fin_fail");
            Err(CommandError::general("finalizer boom"))
        }

        #[finally]
        pub async fn async_fin_fail() -> Result<(), CommandError> {
            record("async_fin_fail");
            Err(CommandError::general("async finalizer boom"))
        }

        #[finally]
        pub fn fin_token(token: String) -> Result<(), CommandError> {
            record(format!("fin_token:{token}"));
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

    #[command]
    async fn failing_async_leaf() -> Result<String, CommandError> {
        record("handler");
        Err(CommandError::general("async handler boom"))
    }

    fn registry() -> FrozenServices {
        let mut services = Services::new();
        services.register(hooks::token::SERVICE).unwrap();
        services.freeze()
    }

    #[test]
    fn interleaved_reverse_order_with_failing_finalizer_in_the_middle() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::before_ok::HOOK);
            hooks.register(hooks::fin_fail::HOOK);
            hooks.register(hooks::after_b::HOOK);
            hooks.register(hooks::fin_b::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(
            take_calls(),
            [
                "before_ok",
                "handler",
                "after_b",
                "after_a",
                "fin_b",
                "fin_fail",
                "fin_a"
            ]
        );
    }

    #[test]
    fn before_failure_finalizes_and_async_finally_is_unpolled() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::before_fail::HOOK);
            hooks.register(hooks::after_a::HOOK);
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::fin_b::HOOK);
        })
        .unwrap();
        let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
        assert_eq!(error.message(), "before boom");
        assert_eq!(take_calls(), ["before_fail", "fin_b", "fin_a"]);

        // An asynchronous before hook is rejected unpolled on the sync path;
        // that rejection still finalizes the sync hooks and never polls async.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::async_before::HOOK);
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::async_fin_fail::HOOK);
            hooks.register(hooks::fin_b::HOOK);
        })
        .unwrap();
        let error = exec_root_sync(None, set, sync_leaf::COMMAND).unwrap_err();
        assert!(
            error
                .message()
                .contains("asynchronous before hook 'async_before'"),
            "unexpected error: {}",
            error.message()
        );
        assert_eq!(take_calls(), ["fin_b", "fin_a"]);
    }

    #[test]
    fn display_and_parse_paths_run_no_hooks() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| hooks.register(hooks::fin_a::HOOK)).unwrap();
        let app = Application::new("tool")
            .version("1.0")
            .hooks(set)
            .root(sync_leaf::COMMAND)
            .unwrap();
        assert!(matches!(
            execute_root(&app, Some("1.0"), ["tool", "--help"]).unwrap(),
            SyncOutcome::Display(_)
        ));
        assert!(matches!(
            execute_root(&app, Some("1.0"), ["tool", "--version"]).unwrap(),
            SyncOutcome::Display(_)
        ));
        assert!(matches!(
            complete(execute_root_async(&app, Some("1.0"), ["tool", "--help"])).unwrap(),
            SyncOutcome::Display(_)
        ));
        assert!(execute_root(&app, None, ["tool", "--bogus"]).is_err());
        assert!(execute_root(&app, None, ["tool", "unexpected"]).is_err());
        assert_eq!(take_calls(), Vec::<String>::new());
    }

    #[test]
    fn sync_executor_rejects_async_command_after_finalizing() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::fin_b::HOOK);
            hooks.register(hooks::async_fin_fail::HOOK);
        })
        .unwrap();
        let error = exec_root_sync(None, set, async_leaf::COMMAND).unwrap_err();
        assert!(
            error.message().contains("minimal sync executor"),
            "unexpected error: {}",
            error.message()
        );
        assert_eq!(take_calls(), ["fin_b", "fin_a"]);
    }

    #[test]
    fn async_handler_failure_preserved_across_multiple_finalizer_failures() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::fin_fail::HOOK);
            hooks.register(hooks::async_fin_fail::HOOK);
        })
        .unwrap();
        let outcome = complete(exec_root_async(None, set, failing_async_leaf::COMMAND)).unwrap();
        let error = returned_result(outcome).unwrap_err();
        assert_eq!(error.message(), "async handler boom");
        assert_eq!(error.exit_code(), 1);
        assert_eq!(
            take_calls(),
            ["handler", "async_fin_fail", "fin_fail", "fin_a"]
        );
    }

    #[test]
    fn finalizer_service_resolution_failure_keeps_primary_and_remaining_finalizers() {
        let _guard = crate::common::lock_serial();
        // The injected service reaches the finalizer when the registry exists.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::fin_token::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_sync(Some(registry()), set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(take_calls(), ["handler", "fin_token:tok", "fin_a"]);

        // Without a registry the injected finalizer fails to resolve; the
        // primary success and the remaining finalizer are unchanged.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::fin_token::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_sync(None, set, sync_leaf::COMMAND).unwrap()),
            "sync-result"
        );
        assert_eq!(take_calls(), ["handler", "fin_a"]);
    }

    #[test]
    fn nested_async_sync_fallback_finalizes() {
        let _guard = crate::common::lock_serial();
        let commands = Commands::compose(|commands| {
            commands.register(sync_leaf::COMMAND);
        })
        .unwrap();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::async_fin_fail::HOOK);
        })
        .unwrap();
        let outcome = complete(execute_nested_async(
            "tool",
            &commands,
            &[],
            None,
            Some(&set),
            None,
            ["tool", "sync-leaf"],
        ))
        .unwrap();
        assert_eq!(returned(outcome), "sync-result");
        assert_eq!(take_calls(), ["handler", "async_fin_fail", "fin_a"]);
    }
}
