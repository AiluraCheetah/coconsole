//! Process-entry driving for the application draft: signal bridge
//! installation, execution, and result writing for sync/async/captured.

use std::process::ExitCode;

use crate::execution::ExecOutcome;
#[cfg(feature = "signals")]
use crate::output::PipelineRendering;
use crate::output::write_process_result_full_with_rendering;

use super::{Application, ProcessOutcome};

impl Application {
    #[cfg(feature = "signals")]
    fn signals_enabled(&self) -> bool {
        self.signals_enabled
    }

    /// Drive one synchronous process entry: install the signal bridge
    /// when enabled, run `execute`, detach the bridge, and write its
    /// result with its resolved rendering.
    pub(super) fn drive(&self, execute: impl FnOnce() -> ExecOutcome) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = crate::input::signals::begin_signal_bridge(self.signals_enabled()) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let (result, secondary, mode, diagnostics) = execute();
        #[cfg(feature = "signals")]
        crate::input::signals::end_signal_bridge(self.signals_enabled());
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Asynchronous counterpart of [`drive`](Self::drive).
    pub(super) async fn drive_async<Fut>(&self, execute: impl FnOnce() -> Fut) -> ExitCode
    where
        Fut: std::future::Future<Output = ExecOutcome>,
    {
        #[cfg(feature = "signals")]
        if let Err(error) = crate::input::signals::begin_signal_bridge(self.signals_enabled()) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let (result, secondary, mode, diagnostics) = execute().await;
        #[cfg(feature = "signals")]
        crate::input::signals::end_signal_bridge(self.signals_enabled());
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Drive one captured in-process entry: install the signal bridge
    /// (rendering an installation failure as captured output), run
    /// `execute`, detach the bridge, and render the captured result.
    pub(super) fn drive_captured(&self, execute: impl FnOnce() -> ExecOutcome) -> ProcessOutcome {
        #[cfg(feature = "signals")]
        if let Err(outcome) =
            crate::input::signals::begin_captured_signal_bridge(self.signals_enabled())
        {
            return outcome;
        }
        let (result, secondary, mode, diagnostics) = execute();
        #[cfg(feature = "signals")]
        crate::input::signals::end_signal_bridge(self.signals_enabled());
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit_code = crate::output::render_captured_with_rendering(
            result,
            &secondary,
            &diagnostics,
            mode.into(),
            &mut stdout,
            &mut stderr,
        );
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }
}
