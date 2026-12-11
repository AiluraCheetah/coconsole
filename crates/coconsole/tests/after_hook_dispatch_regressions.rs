//! After-hook dispatch coverage: an async after-hook failure at the first
//! and last positions in reverse execution order, dependency injection into
//! an awaited async after hook, and help on the asynchronous path.

use coconsole::__internal::{SyncOutcome, execute_root_async};
use coconsole::{Application, FrozenServices, Hooks, Services, command};
use coconsole_test_support::complete;

mod common;
use common::{record, returned, take_calls};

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

    // Help on the asynchronous path runs no after hooks.
    let set = Hooks::compose(|hooks| hooks.register(hook_fns::async_after::HOOK)).unwrap();
    let app = Application::new("tool")
        .hooks(set)
        .root(async_leaf::COMMAND)
        .unwrap();
    assert!(matches!(
        complete(execute_root_async(&app, None, ["tool", "--help"])).unwrap(),
        SyncOutcome::Display(_)
    ));
    assert_eq!(take_calls(), Vec::<String>::new());
}
