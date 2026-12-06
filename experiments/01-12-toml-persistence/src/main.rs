//! Linux-only, isolated persistence proof of concept.
#[cfg(target_os = "linux")]
mod linux {
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;
    use toml_edit::{DocumentMut, Value};

    #[derive(Debug, PartialEq, Eq)]
    enum Failure {
        Open,
        Lock,
        Invalid,
        Stage,
        Injected,
        Replace,
        CommittedUndurable,
    }

    enum Injection {
        None,
        BeforeReplace,
        AfterReplace,
    }

    fn safe_file(path: &Path, lock: bool) -> Result<File, Failure> {
        let mut options = OpenOptions::new();
        options
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        if lock {
            options.write(true).create(true).mode(0o600);
        }
        let file = options.open(path).map_err(|_| Failure::Open)?;
        if !file.metadata().map_err(|_| Failure::Open)?.is_file() {
            return Err(Failure::Open);
        }
        Ok(file)
    }

    fn increment(config: &Path, inject: Injection) -> Result<(), Failure> {
        let parent = config
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut lock_name = config.file_name().ok_or(Failure::Open)?.to_os_string();
        lock_name.push(".lock");

        // Lock a stable sibling inode before reading and hold it until the directory sync.
        // Never remove the lock path; replacing the configuration inode must not split the lock.
        let lock = safe_file(&parent.join(lock_name), true)?;
        lock.lock().map_err(|_| Failure::Lock)?;
        let mut file = safe_file(config, false)?;
        let permissions = file.metadata().map_err(|_| Failure::Open)?.permissions();
        let mut input = String::new();
        file.read_to_string(&mut input)
            .map_err(|_| Failure::Invalid)?;
        let mut document = input.parse::<DocumentMut>().map_err(|_| Failure::Invalid)?;
        let value = document
            .get_mut("counter")
            .and_then(|i| i.as_value_mut())
            .ok_or(Failure::Invalid)?;
        let next = value
            .as_integer()
            .filter(|v| *v >= 0)
            .and_then(|v| v.checked_add(1))
            .ok_or(Failure::Invalid)?;
        let mut changed = Value::from(next);
        *changed.decor_mut() = value.decor().clone();
        *value = changed;

        let mut sibling = tempfile::NamedTempFile::new_in(parent).map_err(|_| Failure::Stage)?;
        sibling
            .write_all(document.to_string().as_bytes())
            .map_err(|_| Failure::Stage)?;
        sibling
            .as_file()
            .set_permissions(permissions)
            .map_err(|_| Failure::Stage)?;
        sibling.as_file().sync_all().map_err(|_| Failure::Stage)?;
        if matches!(inject, Injection::BeforeReplace) {
            return Err(Failure::Injected);
        }
        // Same-directory rename: readers see old or new bytes, never our staging file.
        sibling.persist(config).map_err(|_| Failure::Replace)?;
        // Failure after rename cannot claim that the old contents still exist.
        if matches!(inject, Injection::AfterReplace) {
            return Err(Failure::CommittedUndurable);
        }
        File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|_| Failure::CommittedUndurable)?;
        Ok(())
    }

    pub fn run() -> std::process::ExitCode {
        let mut args = std::env::args_os().skip(1);
        let Some(config) = args.next() else {
            eprintln!(
                "usage: coconsole-poc-toml-persistence FILE [--inject-before-rename|--inject-after-rename]"
            );
            return std::process::ExitCode::FAILURE;
        };
        let inject = match args.next() {
            None => Injection::None,
            Some(flag) if flag == "--inject-before-rename" && args.next().is_none() => {
                Injection::BeforeReplace
            }
            Some(flag) if flag == "--inject-after-rename" && args.next().is_none() => {
                Injection::AfterReplace
            }
            Some(_) => {
                eprintln!("invalid arguments");
                return std::process::ExitCode::FAILURE;
            }
        };
        match increment(Path::new(&config), inject) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(kind) => {
                // Do not expose parser snippets, value text, filenames, or env-derived values.
                eprintln!("transaction failed: {kind:?}");
                std::process::ExitCode::FAILURE
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    return linux::run();

    #[cfg(not(target_os = "linux"))]
    {
        eprintln!("This prototype only verifies Linux persistence.");
        std::process::ExitCode::FAILURE
    }
}
