//! Developer CLI entry point. The binary reports that developer tooling is
//! unavailable and exits with failure.

fn main() -> std::process::ExitCode {
    eprintln!("Coconsole developer tooling is not implemented yet.");
    std::process::ExitCode::FAILURE
}
