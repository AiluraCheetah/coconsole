//! Hook dispatch on the framework-owned Tokio path: before, after and
//! finally hooks run exactly like the caller-polled async path.

#![cfg(feature = "tokio")]

mod common;

mod before {

    use crate::common::{exec_root_tokio, record, returned, take_calls};

    use coconsole::{Hooks, command};

    mod hooks {
        use coconsole::{CommandError, before};

        use super::record;

        #[before]
        pub async fn async_first() -> Result<(), CommandError> {
            record("async_first");
            Ok(())
        }

        #[before]
        pub fn sync_second() -> Result<(), CommandError> {
            record("sync_second");
            Ok(())
        }

        #[before]
        pub async fn failing() -> Result<(), CommandError> {
            record("failing");
            Err(CommandError::general("tokio before hook failed"))
        }
    }

    #[command]
    async fn leaf() -> String {
        record("handler");
        "tokio-result".to_string()
    }

    #[test]
    fn tokio_path_runs_before_hooks_in_order_and_honours_failure() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::async_first::HOOK);
            hooks.register(hooks::sync_second::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
            "tokio-result"
        );
        assert_eq!(take_calls(), ["async_first", "sync_second", "handler"]);

        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::sync_second::HOOK);
            hooks.register(hooks::failing::HOOK);
        })
        .unwrap();
        let error = exec_root_tokio(None, set, leaf::COMMAND).unwrap_err();
        assert_eq!(error.message(), "tokio before hook failed");
        assert_eq!(take_calls(), ["sync_second", "failing"]);
    }
}

mod after {

    use crate::common::{exec_root_tokio, record, returned, take_calls};

    use coconsole::{Hooks, command};

    mod hooks {
        use coconsole::{CommandError, after};

        use super::record;

        #[after]
        pub async fn async_first() -> Result<(), CommandError> {
            record("async_first");
            Ok(())
        }

        #[after]
        pub fn sync_second() -> Result<(), CommandError> {
            record("sync_second");
            Ok(())
        }

        #[after]
        pub async fn failing() -> Result<(), CommandError> {
            record("failing");
            Err(CommandError::general("tokio after hook failed"))
        }
    }

    #[command]
    async fn leaf() -> String {
        record("handler");
        "tokio-result".to_string()
    }

    #[test]
    fn tokio_path_runs_after_hooks_in_reverse_order_and_preserves_primary() {
        let _guard = crate::common::lock_serial();
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::async_first::HOOK);
            hooks.register(hooks::sync_second::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
            "tokio-result"
        );
        assert_eq!(take_calls(), ["handler", "sync_second", "async_first"]);

        // A failing after hook (executed first in reverse order) neither
        // replaces the primary result nor skips the remaining hook.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::sync_second::HOOK);
            hooks.register(hooks::failing::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
            "tokio-result"
        );
        assert_eq!(take_calls(), ["handler", "failing", "sync_second"]);
    }
}

mod finally_hooks {

    use crate::common::{exec_root_tokio, record, returned, take_calls};

    use coconsole::{Hooks, command};

    mod hooks {
        use coconsole::{CommandError, before, finally};

        use super::record;

        #[before]
        pub fn failing_before() -> Result<(), CommandError> {
            record("failing_before");
            Err(CommandError::general("tokio before hook failed"))
        }

        #[finally]
        pub async fn async_first() -> Result<(), CommandError> {
            record("async_first");
            Ok(())
        }

        #[finally]
        pub fn sync_second() -> Result<(), CommandError> {
            record("sync_second");
            Ok(())
        }

        #[finally]
        pub async fn failing() -> Result<(), CommandError> {
            record("failing");
            Err(CommandError::general("tokio finally hook failed"))
        }
    }

    #[command]
    async fn leaf() -> String {
        record("handler");
        "tokio-result".to_string()
    }

    #[test]
    fn failing_finalizer_neither_replaces_primary_nor_skips_rest() {
        let _guard = crate::common::lock_serial();
        // A failing finalizer (executed first in reverse order) neither
        // replaces the primary result nor skips the remaining hook.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::sync_second::HOOK);
            hooks.register(hooks::failing::HOOK);
        })
        .unwrap();
        assert_eq!(
            returned(exec_root_tokio(None, set, leaf::COMMAND).unwrap()),
            "tokio-result"
        );
        assert_eq!(take_calls(), ["handler", "failing", "sync_second"]);
    }
}

mod finally_probes {

    use crate::common::{record, returned, take_calls};

    use coconsole::__internal::{
        SyncOutcome, TokioFlavor, execute_nested_tokio, execute_root_tokio,
    };
    use coconsole::{Application, Commands, Hooks, command};

    mod hooks {
        use coconsole::{CommandError, before, finally};

        use super::record;

        #[before]
        pub fn before_fail() -> Result<(), CommandError> {
            record("before_fail");
            Err(CommandError::general("tokio before boom"))
        }

        #[finally]
        pub fn fin_a() -> Result<(), CommandError> {
            record("fin_a");
            Ok(())
        }

        #[finally]
        pub fn fin_fail() -> Result<(), CommandError> {
            record("fin_fail");
            Err(CommandError::general("tokio finalizer boom"))
        }

        #[finally]
        pub async fn async_fin() -> Result<(), CommandError> {
            record("async_fin");
            Ok(())
        }
    }

    #[command]
    async fn async_leaf() -> String {
        record("handler");
        "async-result".to_string()
    }

    #[command]
    fn sync_leaf() -> String {
        record("handler");
        "sync-result".to_string()
    }

    #[test]
    fn tokio_paths_finalize_root_and_nested_in_reverse_order() {
        let _guard = crate::common::lock_serial();
        // Root, async handler, mixed finalizers: reverse registration order.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::async_fin::HOOK);
        })
        .unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        assert_eq!(
            returned(execute_root_tokio(&app, None, ["tool"]).unwrap()),
            "async-result"
        );
        assert_eq!(take_calls(), ["handler", "async_fin", "fin_a"]);

        // Root, before-hook failure: still finalizes.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::before_fail::HOOK);
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::async_fin::HOOK);
        })
        .unwrap();
        let app = Application::new("tool")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        let error = execute_root_tokio(&app, None, ["tool"]).unwrap_err();
        assert_eq!(error.message(), "tokio before boom");
        assert_eq!(take_calls(), ["before_fail", "async_fin", "fin_a"]);

        let commands = Commands::compose(|commands| {
            commands.register(sync_leaf::COMMAND);
        })
        .unwrap();
        // Nested, sync-only leaf through the sync fallback in `invoke_async`;
        // the async finalizer is still awaited afterwards.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::async_fin::HOOK);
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
        assert_eq!(take_calls(), ["handler", "async_fin", "fin_a"]);

        // Nested, failing finalizer first in reverse order: the primary result
        // is preserved and the remaining finalizer still runs.
        let set = Hooks::compose(|hooks| {
            hooks.register(hooks::fin_a::HOOK);
            hooks.register(hooks::fin_fail::HOOK);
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
        assert_eq!(take_calls(), ["handler", "fin_fail", "fin_a"]);
        // Help stays display-only on the Tokio path: no runtime starts and no
        // finally hook runs.
        let set = Hooks::compose(|hooks| hooks.register(hooks::fin_a::HOOK)).unwrap();
        let app = Application::new("tool")
            .version("1.0")
            .hooks(set)
            .root(async_leaf::COMMAND)
            .unwrap();
        assert!(matches!(
            execute_root_tokio(&app, Some("1.0"), ["tool", "--help"]).unwrap(),
            SyncOutcome::Display(_)
        ));
        assert_eq!(take_calls(), Vec::<String>::new());
    }
}
