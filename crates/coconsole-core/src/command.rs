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
    /// Asynchronous execution: the handler produces a future.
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
/// The metadata type is caller-owned; this contract preserves the declaration
/// metadata without fixing its concrete type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandDeclaration<M> {
    /// The author-declared metadata payload.
    meta: M,
}

impl<M> CommandDeclaration<M> {
    /// Wraps static declaration metadata.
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
    /// The synchronous handler function.
    handler: H,
}

impl<H> SyncInvoker<H> {
    /// Wraps a typed synchronous handler.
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
    /// The asynchronous handler function.
    handler: H,
}

impl<H> AsyncInvoker<H> {
    /// Wraps a typed asynchronous handler.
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
    /// The command declaration (metadata).
    declaration: CommandDeclaration<M>,
    /// The synchronous invoker for the handler.
    invoker: SyncInvoker<H>,
}

impl<M, H> SyncCommand<M, H> {
    /// Creates a synchronous command from declaration metadata and a typed invoker.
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
    /// The command declaration (metadata).
    declaration: CommandDeclaration<M>,
    /// The asynchronous invoker for the handler.
    invoker: AsyncInvoker<H>,
}

impl<M, H> AsyncCommand<M, H> {
    /// Creates an asynchronous command from declaration metadata and a typed invoker.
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
    use super::{AsyncCommand, AsyncInvoker, CommandDeclaration, SyncCommand, SyncInvoker};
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
}
