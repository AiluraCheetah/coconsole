//! Parser-neutral command contracts.
//!
//! These types preserve static declaration information and keep typed invoker
//! construction separate from parsing, execution, I/O and registration.

use crate::capability::Availability;

/// Execution mode represented at the typed boundary.
///
/// This distinguishes synchronous and asynchronous execution contracts without
/// selecting a runner or requiring an async runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ExecutionMode {
    /// Synchronous execution: the handler runs directly and produces a value.
    Sync,
    /// Asynchronous execution: the handler produces a future; polling is left
    /// to a later integration layer.
    Async,
}

impl ExecutionMode {
    /// Availability of asynchronous execution for an invocation selected
    /// on this path: available exactly on the asynchronous path.
    ///
    /// This is the single source for the mode-to-capability rule that
    /// invocation contexts snapshot at dispatch.
    pub const fn async_availability(self) -> Availability {
        match self {
            ExecutionMode::Sync => Availability::Unavailable,
            ExecutionMode::Async => Availability::Available,
        }
    }
}

/// Static declaration information for a command.
///
/// The metadata type is caller-owned so the effective metadata model can evolve
/// without changing this contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandDeclaration<M> {
    meta: M,
}

impl<M> CommandDeclaration<M> {
    /// Wrap static declaration metadata.
    pub const fn new(meta: M) -> Self {
        Self { meta }
    }

    /// The preserved declaration metadata.
    pub const fn meta(&self) -> &M {
        &self.meta
    }
}

/// A typed synchronous command invoker.
///
/// Construction is separate from parsing, execution, I/O and registration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncInvoker<H> {
    handler: H,
}

impl<H> SyncInvoker<H> {
    /// Wrap a typed synchronous handler.
    pub const fn new(handler: H) -> Self {
        Self { handler }
    }

    /// The typed synchronous handler.
    pub const fn handler(&self) -> &H {
        &self.handler
    }

    /// The execution mode represented by this invoker.
    pub const fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Sync
    }
}

/// A typed asynchronous command invoker.
///
/// Construction is separate from parsing, execution, I/O and registration.
/// The handler may return a future; this contract does not poll it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsyncInvoker<H> {
    handler: H,
}

impl<H> AsyncInvoker<H> {
    /// Wrap a typed asynchronous handler.
    pub const fn new(handler: H) -> Self {
        Self { handler }
    }

    /// The typed asynchronous handler.
    pub const fn handler(&self) -> &H {
        &self.handler
    }

    /// The execution mode represented by this invoker.
    pub const fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Async
    }
}

/// A synchronous command contract: static declaration plus typed invoker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncCommand<M, H> {
    declaration: CommandDeclaration<M>,
    invoker: SyncInvoker<H>,
}

impl<M, H> SyncCommand<M, H> {
    /// Create a synchronous command from declaration metadata and a typed invoker.
    pub const fn new(declaration: CommandDeclaration<M>, invoker: SyncInvoker<H>) -> Self {
        Self {
            declaration,
            invoker,
        }
    }

    /// The static declaration information.
    pub const fn declaration(&self) -> &CommandDeclaration<M> {
        &self.declaration
    }

    /// The typed synchronous invoker.
    pub const fn invoker(&self) -> &SyncInvoker<H> {
        &self.invoker
    }

    /// The execution mode represented by this command contract.
    pub const fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Sync
    }
}

/// An asynchronous command contract: static declaration plus typed invoker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsyncCommand<M, H> {
    declaration: CommandDeclaration<M>,
    invoker: AsyncInvoker<H>,
}

impl<M, H> AsyncCommand<M, H> {
    /// Create an asynchronous command from declaration metadata and a typed invoker.
    pub const fn new(declaration: CommandDeclaration<M>, invoker: AsyncInvoker<H>) -> Self {
        Self {
            declaration,
            invoker,
        }
    }

    /// The static declaration information.
    pub const fn declaration(&self) -> &CommandDeclaration<M> {
        &self.declaration
    }

    /// The typed asynchronous invoker.
    pub const fn invoker(&self) -> &AsyncInvoker<H> {
        &self.invoker
    }

    /// The execution mode represented by this command contract.
    pub const fn execution_mode(&self) -> ExecutionMode {
        ExecutionMode::Async
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AsyncCommand, AsyncInvoker, CommandDeclaration, ExecutionMode, SyncCommand, SyncInvoker,
    };
    use core::future::{Future, Ready, ready};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct Meta {
        name: &'static str,
    }

    fn greet(name: &str) -> String {
        format!("Hello, {name}!")
    }

    fn greet_async(name: &str) -> Ready<String> {
        ready(format!("Hello, {name}!"))
    }

    #[test]
    fn sync_command_constructs_statically_and_preserves_declaration() {
        static DECLARATION: CommandDeclaration<Meta> =
            CommandDeclaration::new(Meta { name: "greet" });
        static COMMAND: SyncCommand<Meta, fn(&str) -> String> =
            SyncCommand::new(DECLARATION, SyncInvoker::new(greet));

        assert_eq!(COMMAND.declaration().meta().name, "greet");
        assert_eq!((COMMAND.invoker().handler())("World"), "Hello, World!");
    }

    #[test]
    fn async_command_constructs_statically_and_keeps_future_unpolled() {
        static DECLARATION: CommandDeclaration<Meta> =
            CommandDeclaration::new(Meta { name: "greet" });
        static COMMAND: AsyncCommand<Meta, fn(&str) -> Ready<String>> =
            AsyncCommand::new(DECLARATION, AsyncInvoker::new(greet_async));

        assert_eq!(COMMAND.declaration().meta().name, "greet");

        let future = (COMMAND.invoker().handler())("World");
        fn assert_future<F: Future<Output = String>>(_: &F) {}
        assert_future(&future);
        drop(future);
    }

    #[test]
    fn sync_and_async_shapes_are_distinct() {
        let declaration = CommandDeclaration::new(Meta { name: "greet" });
        let sync = SyncCommand::new(declaration, SyncInvoker::new(greet));
        let async_command = AsyncCommand::new(declaration, AsyncInvoker::new(greet_async));

        let sync_handler: fn(&str) -> String = *sync.invoker().handler();
        let async_handler: fn(&str) -> Ready<String> = *async_command.invoker().handler();

        assert_eq!(sync_handler("World"), "Hello, World!");

        let future = async_handler("World");
        fn assert_future<F: Future<Output = String>>(_: &F) {}
        assert_future(&future);
        drop(future);

        fn accepts_sync<M, H>(_: &SyncCommand<M, H>) {}
        fn accepts_async<M, H>(_: &AsyncCommand<M, H>) {}
        accepts_sync(&sync);
        accepts_async(&async_command);
    }

    #[test]
    fn execution_mode_is_represented_at_the_typed_boundary() {
        let declaration = CommandDeclaration::new(Meta { name: "greet" });
        let sync = SyncCommand::new(declaration, SyncInvoker::new(greet));
        let async_command = AsyncCommand::new(declaration, AsyncInvoker::new(greet_async));

        assert_eq!(sync.execution_mode(), ExecutionMode::Sync);
        assert_eq!(sync.invoker().execution_mode(), ExecutionMode::Sync);
        assert_eq!(async_command.execution_mode(), ExecutionMode::Async);
        assert_eq!(
            async_command.invoker().execution_mode(),
            ExecutionMode::Async
        );
        assert_ne!(ExecutionMode::Sync, ExecutionMode::Async);

        // The mode is available in const contexts (typed boundary, no runtime).
        const SYNC_MODE: ExecutionMode =
            SyncInvoker::<fn(&str) -> String>::new(greet).execution_mode();
        const ASYNC_MODE: ExecutionMode =
            AsyncInvoker::<fn(&str) -> Ready<String>>::new(greet_async).execution_mode();
        assert_eq!(SYNC_MODE, ExecutionMode::Sync);
        assert_eq!(ASYNC_MODE, ExecutionMode::Async);

        // The mode-to-capability rule: async is available exactly on the
        // async path, in const contexts too.
        assert_eq!(
            ExecutionMode::Sync.async_availability(),
            crate::capability::Availability::Unavailable
        );
        assert_eq!(
            ExecutionMode::Async.async_availability(),
            crate::capability::Availability::Available
        );
        const ASYNC_AVAILABILITY: crate::capability::Availability =
            ExecutionMode::Async.async_availability();
        assert_eq!(
            ASYNC_AVAILABILITY,
            crate::capability::Availability::Available
        );
    }
}
