use std::{
    io::{self, Write},
    process::{Command, ExitCode, Output, Stdio},
};

fn main() -> ExitCode {
    match check_staged() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("staged-rustfmt: {error}");
            ExitCode::FAILURE
        }
    }
}

fn check_staged() -> io::Result<bool> {
    // Raw, NUL-delimited records expose the index's exact blob IDs, even for
    // unusual filenames or partially staged files. Renames count as add/delete.
    let diff = git_output(&[
        "diff",
        "--cached",
        "--raw",
        "--no-abbrev",
        "--no-renames",
        "--no-ext-diff",
        "--diff-filter=AMT",
        "-z",
        "--",
        "*.rs",
    ])?;
    let mut valid = true;
    if diff.is_empty() {
        return Ok(true);
    }
    let records = diff
        .strip_suffix(&[0])
        .ok_or_else(|| io::Error::other("unterminated git diff output"))?;
    let mut fields = records.split(|byte| *byte == 0);
    while let Some(header) = fields.next() {
        let path = fields
            .next()
            .ok_or_else(|| io::Error::other("missing staged path"))?;
        let header = std::str::from_utf8(header).map_err(io::Error::other)?;
        // :old-mode new-mode old-oid new-oid status
        let mut metadata = header.split_ascii_whitespace();
        let (Some(mode), Some(oid)) = (metadata.nth(1), metadata.nth(1)) else {
            return Err(io::Error::other("unexpected git diff record"));
        };
        if !matches!(mode, "100644" | "100755") {
            continue; // Not a regular file (for example, a symlink).
        }

        let blob = git_output(&["cat-file", "blob", oid])?;
        if !check_blob(&blob)? {
            valid = false;
            eprintln!(
                "staged-rustfmt: {} (staged content)",
                String::from_utf8_lossy(path)
            );
        }
    }
    if !valid {
        eprintln!("Format the affected Rust files and stage the intended changes again.");
    }
    Ok(valid)
}

fn check_blob(blob: &[u8]) -> io::Result<bool> {
    // Stdin prevents rustfmt from opening working-tree files or child modules.
    // The edition arguments match the workspace edition rather than rustfmt's
    // default for stdin.
    let mut formatter = Command::new("rustfmt")
        .args([
            "--edition",
            "2024",
            "--style-edition",
            "2024",
            "--emit",
            "stdout",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| io::Error::other(format!("cannot start rustfmt: {error}")))?;
    // rustfmt reads stdin to EOF before writing stdout. The bytes are compared
    // directly: rustfmt --check on stdin can print a diff yet exit zero.
    let written = formatter
        .stdin
        .take()
        .expect("rustfmt stdin is piped")
        .write_all(blob);
    let output = formatter.wait_with_output()?;
    if !output.status.success() {
        return Ok(false);
    }
    written?;
    // Stdin formatting can emit LF even for CRLF input. An otherwise formatted
    // file is not rejected solely because of its line endings.
    Ok(lines(&output.stdout).eq(lines(blob)))
}

fn lines(bytes: &[u8]) -> impl Iterator<Item = (&[u8], bool)> {
    bytes.split_inclusive(|byte| *byte == b'\n').map(|line| {
        if let Some(body) = line.strip_suffix(b"\r\n") {
            (body, true)
        } else if let Some(body) = line.strip_suffix(b"\n") {
            (body, true)
        } else {
            (line, false)
        }
    })
}

fn git_output(args: &[&str]) -> io::Result<Vec<u8>> {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new("git").args(args).output()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&stderr).trim()
        )));
    }
    Ok(stdout)
}
