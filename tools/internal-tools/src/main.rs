use std::{env, fs, path::PathBuf, process};

use commitlint_rs::{
    config::{self, Config},
    message::{self, Message},
    result::Violation,
};

#[tokio::main]
async fn main() {
    let Some(message_path) = env::args_os().nth(1) else {
        eprintln!("Usage: commitlint-hook <commit-message-file>");
        process::exit(2);
    };

    let message = match fs::read_to_string(&message_path) {
        Ok(message) => message,
        Err(error) => {
            eprintln!(
                "commitlint-hook: cannot read {}: {error}",
                PathBuf::from(message_path).display()
            );
            process::exit(2);
        }
    };

    let config = match config::load(None).await {
        Ok(config) => config,
        Err(error) => {
            eprintln!("commitlint-hook: {error}");
            process::exit(2);
        }
    };

    match lint(&message, &config).await {
        Ok(violations) if violations.is_empty() => {}
        Ok(violations) => {
            for violation in violations {
                eprintln!("{:?}: {}", violation.level, violation.message);
            }
            process::exit(1);
        }
        Err(error) => {
            eprintln!("commitlint-hook: unable to validate commit message: {error}");
            process::exit(2);
        }
    }
}

async fn lint(raw: &str, config: &Config) -> Result<Vec<Violation>, std::fmt::Error> {
    Ok(message::validate(&Message::new(raw.to_owned()), config)
        .await?
        .violations)
}
