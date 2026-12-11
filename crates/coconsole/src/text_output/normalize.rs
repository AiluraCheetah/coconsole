//! Normalization of synchronous outcomes into command outcomes.

use std::any::Any;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::outcome::CommandOutcome;
use crate::execution::SyncOutcome;
use crate::native_return::PreservedNative;

use super::mode::PipelineRendering;
use super::render::validated_exit_code;

/// Normalization stage of the single output pipeline: maps
/// the dispatch result to the core outcome. Display text is already
/// formatted and passes verbatim; a returned native value is normalized
/// by type identity; an `Err` is already classified. This is the sole
/// conversion site — the process and captured entry points below share
/// it, so their rendering cannot diverge. Typed native values are
/// preserved here before this conversion; the typed-secret
/// redaction boundary applies at the same stage, before
/// any stream write, replacing a secret-carrying failure with the
/// fixed secret failure (see `secret`).
pub(super) fn normalize_sync_outcome(
    result: Result<SyncOutcome, CommandError>,
    rendering: PipelineRendering,
) -> CommandOutcome<String> {
    match result {
        // Display text (help/version) is the recorded exception: it
        // stays display text on stdout under every rendering
        // and never reaches machine normalization.
        Ok(SyncOutcome::Display(text)) => CommandOutcome::Success(text),
        Ok(SyncOutcome::Returned(value)) => {
            let preserved = crate::native_return::preserve_erased_native_return(value);
            match rendering {
                PipelineRendering::Text => preserved.into_outcome(),
                PipelineRendering::Machine => preserved.into_machine_outcome(),
            }
        }
        // A classified failure whose source chain carries a typed
        // secret is replaced by the fixed secret failure
        // before any stream write, in either rendering.
        Err(error) => CommandOutcome::Failure(crate::secret::replace_secret_failure(error)),
    }
}
