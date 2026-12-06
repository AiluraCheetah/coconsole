#![forbid(unsafe_code)]
// Unpublished platform probe; this does not change Coconsole's runtime contract.

use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

const PIPE_ERROR: u8 = 74;
#[cfg(feature = "locks")]
const LOCK_UNAVAILABLE: u8 = 75;
const USAGE: u8 = 2;

fn run() -> io::Result<u8> {
    let mut arguments = env::args_os().skip(1);
    match arguments.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("path") => {
            let path = arguments
                .next()
                .ok_or_else(|| io::Error::other("missing pathname"))?;
            io::stdout().write_all(&std::fs::read(path)?)?;
            Ok(0)
        }
        #[cfg(unix)]
        Some("arg-bytes") => {
            use std::os::unix::ffi::OsStrExt;
            let arg = arguments
                .next()
                .ok_or_else(|| io::Error::other("missing byte argument"))?;
            io::stdout().write_all(arg.as_bytes())?;
            Ok(0)
        }
        Some("exit") => match arguments
            .next()
            .and_then(|arg| arg.into_string().ok())
            .as_deref()
        {
            Some("42") => Ok(42),
            _ => Ok(USAGE),
        },
        Some("pipe") => {
            let chunk = [b'x'; 8192];
            let mut out = io::stdout().lock();
            for _ in 0..512 {
                if let Err(error) = out.write_all(&chunk) {
                    if error.kind() == io::ErrorKind::BrokenPipe {
                        return Ok(PIPE_ERROR);
                    }
                    return Err(error);
                }
            }
            out.flush()?;
            Ok(0)
        }
        #[cfg(feature = "locks")]
        Some("lock-check") => {
            let path = arguments
                .next()
                .ok_or_else(|| io::Error::other("missing lock file"))?;
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)?;
            match fs2::FileExt::try_lock_exclusive(&file) {
                Ok(()) => Ok(0),
                Err(error)
                    if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() =>
                {
                    Ok(LOCK_UNAVAILABLE)
                }
                Err(error) => Err(error),
            }
        }
        #[cfg(feature = "signals")]
        Some("signal") => {
            // This fixture verifies a single interrupt handshake, not daemon supervision.
            let (sender, receiver) = std::sync::mpsc::channel();
            ctrlc::set_handler(move || {
                let _ = sender.send(());
            })
            .map_err(io::Error::other)?;
            println!("ready");
            io::stdout().flush()?;
            if arguments.next().is_some() {
                return Ok(0); // Registration-only probe where scripted delivery isn't supplied.
            }
            receiver
                .recv_timeout(std::time::Duration::from_secs(5))
                .map_err(io::Error::other)?;
            println!("interrupted");
            Ok(0)
        }
        _ => Ok(USAGE),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod feature_tests {
    #[cfg(feature = "json")]
    #[test]
    fn json_data_round_trip() {
        let data: serde_json::Value = serde_json::from_str(r#"{"result":42}"#).unwrap();
        assert_eq!(data["result"], 42);
    }

    #[cfg(feature = "config")]
    #[test]
    fn toml_fixture() {
        let config: toml::Table = "result = 42".parse().unwrap();
        assert_eq!(config["result"].as_integer(), Some(42));
    }

    #[cfg(feature = "async")]
    #[test]
    fn current_thread_fixture() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let caller = std::thread::current().id();
        assert_eq!(
            runtime.block_on(async { std::thread::current().id() }),
            caller
        );
    }

    #[cfg(feature = "multithread")]
    #[test]
    fn multithread_opt_in_runs_on_workers() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .build()
            .unwrap();
        let caller = std::thread::current().id();
        let worker = runtime.block_on(async {
            tokio::spawn(async { std::thread::current().id() })
                .await
                .unwrap()
        });
        assert_ne!(worker, caller);
    }
}
