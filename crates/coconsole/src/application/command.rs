use super::*;

impl CommandApplication {
    /// Selects and runs one synchronous leaf from process arguments.
    ///
    /// As on the standalone root, an asynchronous leaf is rejected here
    /// without being polled; [`run_async`](Self::run_async) is the entry
    /// point for trees containing asynchronous leaves.
    pub fn run(self) -> ExitCode {
        self.run_inner(None)
    }

    /// Runs one synchronous leaf with an explicit per-call output mode
    /// (SPEC-16, #20); precedence and failure behavior match
    /// [`RootApplication::run_with_output_mode`].
    pub fn run_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_inner(Some(mode))
    }

    fn run_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let (result, secondary, mode, diagnostics) = execute_application_full(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.hooks.as_ref(),
            self.application.version.as_deref(),
            per_call_mode,
            std::env::args_os(),
        );
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Selects and runs one leaf from process arguments through the
    /// asynchronous path and returns its status when polled.
    ///
    /// Like the standalone root's `run_async`, this builds the execution
    /// future without polling or blocking: dropping it before completion
    /// cancels cooperatively, asynchronous leaves resolve sync and async
    /// dependencies (async singleton waits park on wakers; synchronous
    /// constructors run inline and may block the polling thread), and no
    /// runtime is required by the framework itself.
    pub async fn run_async(self) -> ExitCode {
        self.run_async_inner(None).await
    }

    /// Runs one leaf through the asynchronous path with an explicit
    /// per-call output mode (SPEC-16, #20); precedence and failure
    /// behavior match [`RootApplication::run_async_with_output_mode`].
    pub async fn run_async_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_async_inner(Some(mode)).await
    }

    async fn run_async_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        let (result, secondary, mode, diagnostics) = execute_application_async_full(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.hooks.as_ref(),
            self.application.version.as_deref(),
            per_call_mode,
            args,
        )
        .await;
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Selects and runs one leaf from process arguments on a framework-owned
    /// Tokio runtime and returns its status.
    ///
    /// The `tokio`-feature counterpart of [`run_async`](Self::run_async):
    /// this entry owns runtime creation, `block_on` driving, and runtime
    /// drop for the duration of the call. The flavor is `current_thread`
    /// unless the application opted in before running — on the draft with
    /// `.tokio_multithread()`, or with this type's composed setter — under
    /// the `tokio-multithread` feature. From a thread already inside a Tokio
    /// runtime it creates no nested runtime and polls nothing, returning a
    /// general failure; [`run_async`](Self::run_async) runs on the existing
    /// runtime in that context instead. Help and version need no runtime, and
    /// [`run`](Self::run) remains the runtime-free synchronous entry.
    #[cfg(feature = "tokio")]
    pub fn run_tokio(self) -> ExitCode {
        self.run_tokio_inner(None)
    }

    /// Runs one leaf on a framework-owned Tokio runtime with an
    /// explicit per-call output mode (SPEC-16, #20); precedence and
    /// failure behavior match
    /// [`RootApplication::run_tokio_with_output_mode`].
    #[cfg(feature = "tokio")]
    pub fn run_tokio_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_tokio_inner(Some(mode))
    }

    #[cfg(feature = "tokio")]
    fn run_tokio_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let (result, secondary, mode, diagnostics) = execute_application_tokio_full(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.hooks.as_ref(),
            self.application.version.as_deref(),
            self.application.tokio_flavor,
            per_call_mode,
            std::env::args_os(),
        );
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Opts into the multithread Tokio flavor on an already-composed
    /// application, before running it.
    ///
    /// Mirrors [`RootApplication::tokio_multithread`]: the flavor
    /// may be declared on the draft with
    /// [`Application::tokio_multithread`] before composition, or set here
    /// after composition and before execution instead — after the terminal
    /// selection the draft setter itself is gone, so this composed setter
    /// is the way to opt in on either composed type. This needs `&mut`
    /// access, so it cannot run while an invocation is in flight (the
    /// entry points consume the application or borrow it); between
    /// repeated in-process invocations the holder of `&mut` may still
    /// change the flavor for later calls. Available only with the
    /// `tokio-multithread` feature.
    #[cfg(feature = "tokio-multithread")]
    pub fn tokio_multithread(&mut self) {
        // Declarative multithread opt-in (#308).
        self.application.tokio_flavor = TokioFlavor::MultiThread;
    }

    /// Executes one leaf in-process with explicit arguments and captured
    /// framework output.
    ///
    /// This borrows the application instead of consuming it, so the
    /// same composed application can be invoked repeatedly — the
    /// entry point for a consumer-owned persistent loop:
    /// the consumer owns polling, scheduling, restart and
    /// supervision policy and calls this again for the next unit of
    /// work, while the framework starts no loop, supervisor,
    /// scheduler or queue of its own. Each call is one independent
    /// invocation with a fresh
    /// [`CancellationToken`](crate::CancellationToken), per-call hook
    /// execution and service resolution, and the shared frozen
    /// registry; explicit `args` normally start with the invocation
    /// name, like process arguments. With the `signals` opt-in the
    /// bridge is installed for the duration of the call, so a
    /// supported signal cancels the in-flight invocation; between
    /// calls the consumer's loop condition governs shutdown. Runs
    /// the synchronous path unless the multithread flavor was opted
    /// into, in which case it runs the Tokio path; hook `eprintln!`
    /// output is not captured.
    pub fn try_run_with_args<I, T>(&self, args: I) -> ProcessOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        self.try_run_inner(args, None)
    }

    /// Executes one leaf in-process with explicit arguments, captured
    /// framework output, and an explicit per-call output mode
    /// (SPEC-16, #20); precedence and failure behavior match
    /// [`RootApplication::try_run_with_args_and_output_mode`].
    pub fn try_run_with_args_and_output_mode<I, T>(
        &self,
        args: I,
        mode: OutputMode,
    ) -> ProcessOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        self.try_run_inner(args, Some(mode))
    }

    fn try_run_inner<I, T>(&self, args: I, per_call_mode: Option<OutputMode>) -> ProcessOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        // Consumer-owned persistent applications (#214, SPEC-23).
        #[cfg(feature = "signals")]
        if let Err(outcome) = begin_captured_signal_bridge(self.application.signals_enabled) {
            return outcome;
        }
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        #[cfg(feature = "tokio")]
        let use_tokio = matches!(self.application.tokio_flavor, TokioFlavor::MultiThread);
        #[cfg(not(feature = "tokio"))]
        let use_tokio = false;
        let exit_code = if use_tokio {
            #[cfg(feature = "tokio")]
            {
                let (result, secondary, mode, diagnostics) = execute_application_tokio_full(
                    self.application.identity.name(),
                    &self.commands,
                    self.commands.global_flags(),
                    self.application.services.as_ref(),
                    self.application.hooks.as_ref(),
                    self.application.version.as_deref(),
                    self.application.tokio_flavor,
                    per_call_mode,
                    args,
                );
                crate::text_output::render_captured_with_rendering(
                    result,
                    &secondary,
                    &diagnostics,
                    mode.into(),
                    &mut stdout,
                    &mut stderr,
                )
            }
            #[cfg(not(feature = "tokio"))]
            {
                unreachable!("multithread flavor requires the tokio feature")
            }
        } else {
            let (result, secondary, mode, diagnostics) = execute_application_full(
                self.application.identity.name(),
                &self.commands,
                self.commands.global_flags(),
                self.application.services.as_ref(),
                self.application.hooks.as_ref(),
                self.application.version.as_deref(),
                per_call_mode,
                args,
            );
            crate::text_output::render_captured_with_rendering(
                result,
                &secondary,
                &diagnostics,
                mode.into(),
                &mut stdout,
                &mut stderr,
            )
        };
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }
}
