pub struct Watts(u32);
pub type Reply = String;

mod api {
    pub use ::renamed_facade::command as publish;
}

mod handlers {
    use crate::api::publish;

    // Alias resolution is tested from the actual expansion site.
    mod renamed_facade {
        mod __internal {}
    }

    // The re-exported attribute preserves public access and super-relative types.
    #[publish]
    pub fn power_on(watts: super::Watts) -> super::Reply {
        (watts.0 + 1).to_string()
    }

    // An enabled conditional async command remains accessible at crate scope.
    #[publish]
    #[cfg_attr(all(), cfg(all()))]
    pub(crate) async fn power_off(watts: super::Watts) -> super::Reply {
        (watts.0 - 1).to_string()
    }

    // Restricted visibility follows the handler through its companion module.
    #[publish]
    #[cfg(any(unix, windows))]
    pub(super) fn inspect(watts: super::Watts) -> super::Reply {
        watts.0.to_string()
    }

    // Both private surfaces remain available from inside the defining module.
    #[publish]
    fn private() {}

    pub fn use_private() {
        private();
        (private::COMMAND.__typed().invoker().handler())();
    }
}

use handlers::power_on as start;

// The `complete` helper in this fixture source polls a future
// once and panics if the poll is pending, exercising
// single-poll completion of the generated async command
// invoker in this fixture source.
fn complete<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut pin = std::pin::pin!(future);
    let mut ctx = std::task::Context::from_waker(std::task::Waker::noop());
    match pin.as_mut().poll(&mut ctx) {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("fixture future must complete immediately"),
    }
}

// Re-exporting the handler name must also carry its companion module.
fn main() {
    let sync = start::COMMAND.__typed();
    let identity = sync.declaration().meta().identity();
    let asynchronous = handlers::power_off::COMMAND.__typed();
    // The Rust name and CLI spelling are distinct; injected types are not CLI inputs.
    assert_eq!(identity.declared_name().as_str(), "power_on");
    assert_eq!(identity.effective_name().as_str(), "power-on");
    assert!(sync.declaration().meta().inputs().is_empty());
    // Typed descriptors carry their execution mode.
    assert_eq!(
        sync.execution_mode(),
        renamed_facade::__internal::ExecutionMode::Sync
    );
    assert_eq!(
        asynchronous.execution_mode(),
        renamed_facade::__internal::ExecutionMode::Async
    );
    // Calling either generated invoker must agree with calling its original handler.
    assert_eq!(start(Watts(2)), (sync.invoker().handler())(Watts(2)));
    assert_eq!(
        complete(handlers::power_off(Watts(2))),
        complete((asynchronous.invoker().handler())(Watts(2))),
    );
    #[cfg(any(unix, windows))]
    {
        let restricted = handlers::inspect::COMMAND.__typed();
        assert_eq!(
            handlers::inspect(Watts(3)),
            (restricted.invoker().handler())(Watts(3))
        );
    }
    handlers::use_private();
}
