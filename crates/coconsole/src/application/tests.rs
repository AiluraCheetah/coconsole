use super::*;
use crate::__internal::{
    CommandIdentity, CommandMetadata, CommandName, InputKind, PublicInput, SchemaVersion,
    Validation, generated_command,
};

#[test]
fn rejects_bad_root_metadata_before_binding() {
    // Malformed technical descriptor: repeated positionals cannot be published.
    const NAME: CommandName<'static> = CommandName::new("value");
    const INPUT: PublicInput<'static> =
        PublicInput::new(NAME, InputKind::Positional, Validation::None);
    const INPUTS: &[PublicInput<'static>] = &[INPUT, INPUT];
    let descriptor = generated_command(
        (),
        |_| {
            let name = CommandName::new("calculate");
            CommandMetadata::new(
                CommandIdentity::new(name, name, &[]),
                SchemaVersion::new(1),
                INPUTS,
            )
        },
        None,
        None,
    );
    assert!(matches!(
        Application::new("sum").root(descriptor),
        Err(RegistrationError::DuplicateInput {
            command: "calculate",
            input: "value"
        })
    ));
}

#[cfg(feature = "tokio-multithread")]
#[test]
fn tokio_multithread_opt_in_records_multi_thread_flavor() {
    fn descriptor() -> crate::__internal::CommandDescriptor<()> {
        generated_command(
            (),
            |_| {
                let name = CommandName::new("calculate");
                CommandMetadata::new(
                    CommandIdentity::new(name, name, &[]),
                    SchemaVersion::new(1),
                    &[],
                )
            },
            None,
            None,
        )
    }

    let plain = Application::new("sum")
        .root(descriptor())
        .expect("plain root");
    assert_eq!(plain.tokio_flavor(), TokioFlavor::CurrentThread);

    let multi = Application::new("sum")
        .tokio_multithread()
        .root(descriptor())
        .expect("multi root");
    assert_eq!(multi.tokio_flavor(), TokioFlavor::MultiThread);
}
