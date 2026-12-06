//! Experimental typed adapter generation. Fixture transport is not a CLI API.
//! ```compile_fail
//! use poc_handler_attribute::handler;
//! #[handler]
//! fn generic<T>(#[arg] input: T) {}
//! ```
//! ```compile_fail
//! use poc_handler_attribute::handler;
//! struct Service;
//! #[handler]
//! fn borrowed(service: &Service) {}
//! ```

use std::{collections::BTreeMap, str::FromStr};

#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
    Positional(usize),
    Flag(String),
    Service,
}

struct Context<'a> {
    positionals: &'a [&'a str],
    flags: &'a BTreeMap<&'a str, &'a str>,
    factor: Option<u16>,
}

impl Context<'_> {
    fn positional<T: FromStr>(&self, index: usize) -> Result<T, InputError> {
        self.positionals
            .get(index)
            .and_then(|s| s.parse().ok())
            .ok_or(InputError::Positional(index))
    }

    fn flag<T: FromStr>(&self, key: &str) -> Result<T, InputError> {
        self.flags
            .get(key)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| InputError::Flag(key.to_owned()))
    }
}

trait ReadGroup: Sized {
    fn read(context: &Context<'_>) -> Result<Self, InputError>;
}

trait Resolve: Sized {
    fn resolve(context: &Context<'_>) -> Result<Self, InputError>;
}

struct Scaling(u16);
impl Resolve for Scaling {
    fn resolve(context: &Context<'_>) -> Result<Self, InputError> {
        context.factor.map(Self).ok_or(InputError::Service)
    }
}

struct Output {
    separator: char,
    suffix: String,
}
impl ReadGroup for Output {
    fn read(context: &Context<'_>) -> Result<Self, InputError> {
        Ok(Self {
            separator: context.flag("separator")?,
            suffix: context.flag("suffix")?,
        })
    }
}

#[poc_handler_attribute::handler]
fn render(
    #[arg] label: String,
    #[arg] count: u16,
    #[flag] repeat: bool,
    scale: Scaling,
    #[args] output: Output,
) -> String {
    let amount = if repeat {
        u32::from(count) * u32::from(scale.0)
    } else {
        u32::from(count)
    };
    format!("{label}{}{amount}{}", output.separator, output.suffix)
}

/// Entrypoint only for this harness. An application does not expose `Context`.
pub fn fixture(
    positionals: &[&str],
    flags: &BTreeMap<&str, &str>,
    factor: Option<u16>,
) -> Result<String, InputError> {
    invoke_render(&Context {
        positionals,
        flags,
        factor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handwritten_control(context: &Context<'_>) -> Result<String, InputError> {
        Ok(render(
            context.positional(0)?,
            context.positional(1)?,
            context.flag("repeat")?,
            Scaling::resolve(context)?,
            Output::read(context)?,
        ))
    }

    #[test]
    fn generated_and_handwritten_control_agree_on_success_and_failure() {
        let flags = BTreeMap::from([("repeat", "true"), ("separator", ":"), ("suffix", "!")]);
        for (positionals, factor) in [
            (&["cost", "4"][..], Some(3)),
            (&["cost", "invalid"][..], Some(3)),
            (&["cost", "4"][..], None),
        ] {
            let context = Context {
                positionals,
                flags: &flags,
                factor,
            };
            assert_eq!(invoke_render(&context), handwritten_control(&context));
        }
    }

    #[test]
    fn preserves_direct_calls_and_extracts_heterogeneous_roles() {
        let flags = BTreeMap::from([("repeat", "true"), ("separator", ":"), ("suffix", "!")]);
        let expected = render(
            "cost".to_owned(),
            4,
            true,
            Scaling(3),
            Output {
                separator: ':',
                suffix: "!".to_owned(),
            },
        );
        assert_eq!(fixture(&["cost", "4"], &flags, Some(3)), Ok(expected));
        assert_eq!(
            fixture(&["cost", "4"], &flags, Some(3)),
            Ok("cost:12!".into())
        );
    }

    #[test]
    fn rejects_invalid_inputs_without_treating_services_as_cli_flags() {
        let mut flags = BTreeMap::from([
            ("repeat", "true"),
            ("separator", ":"),
            ("suffix", "!"),
            ("scale", "5"),
        ]);
        assert_eq!(
            fixture(&["cost", "x"], &flags, Some(3)),
            Err(InputError::Positional(1))
        );
        assert_eq!(
            fixture(&["cost", "4"], &flags, None),
            Err(InputError::Service)
        );
        flags.remove("suffix");
        assert_eq!(
            fixture(&["cost", "4"], &flags, Some(3)),
            Err(InputError::Flag("suffix".into()))
        );
    }
}
