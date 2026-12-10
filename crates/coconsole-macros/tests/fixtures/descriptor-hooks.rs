use renamed_facade::__internal::ExecutionMode;
use renamed_facade::{HookKind, Hooks};

mod local {
    use renamed_facade::{CommandError, after, before, finally};

    #[before]
    pub(super) fn check(value: u32) -> Result<(), CommandError> {
        if value > 0 {
            Ok(())
        } else {
            Err(CommandError::general("zero"))
        }
    }

    #[after]
    pub(super) async fn observe() -> Result<(), CommandError> {
        Ok(())
    }

    #[finally]
    pub(super) fn cleanup() -> Result<(), CommandError> {
        Ok(())
    }
}

// Downstream-shaped fixture: this source is generated into a temp crate
// whose only workspace dependency is the facade alias (see
// tests/run-fixtures.py), so it cannot share coconsole-test-support;
// the single-poll copy is deliberate (#307).
fn complete<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("fixture future must complete immediately"),
    }
}

fn main() {
    let sync_typed = local::check::HOOK.__typed();
    assert_eq!(sync_typed.execution_mode(), ExecutionMode::Sync);
    assert_eq!(sync_typed.declaration().meta().declared_name(), "check");
    assert_eq!(sync_typed.declaration().meta().kind(), HookKind::Before);
    assert!((sync_typed.invoker().handler())(1).is_ok());
    assert!((sync_typed.invoker().handler())(0).is_err());

    let async_typed = local::observe::HOOK.__typed();
    assert_eq!(async_typed.execution_mode(), ExecutionMode::Async);
    assert_eq!(async_typed.declaration().meta().kind(), HookKind::After);
    assert!(complete((async_typed.invoker().handler())()).is_ok());

    let set = Hooks::compose(|hooks| {
        hooks.register(local::check::HOOK);
        hooks.register(local::observe::HOOK);
        hooks.register(local::cleanup::HOOK);
    })
    .expect("hooks compose");
    let summary: Vec<(&str, HookKind, ExecutionMode)> = set
        .entries()
        .iter()
        .map(|entry| (entry.declared_name(), entry.kind(), entry.mode()))
        .collect();
    assert_eq!(
        summary,
        [
            ("check", HookKind::Before, ExecutionMode::Sync),
            ("observe", HookKind::After, ExecutionMode::Async),
            ("cleanup", HookKind::Finally, ExecutionMode::Sync),
        ]
    );
    println!("hooks ok");
}
