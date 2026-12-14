use ::renamed_facade::{
    __internal::{FlagInput, InputKind, PublicInput},
    command,
};

mod declaration {
    use ::renamed_facade::Args;

    // This group combines one typed positional and a named option with an explicit short spelling.
    #[derive(Args)]
    pub(super) struct Options {
        #[validate(string(min_length = 1))]
        #[arg]
        pub(super) origin: String,
        #[validate(int(min = 1))]
        #[flag(short = 'j')]
        pub(super) jobs: u16,
    }
}

use declaration::Options as BuildOptions;

struct Service(u32);

// The grouped handler mixes a direct positional, an explicit group, and a separately injected service.
#[command]
fn grouped(#[arg] target: String, #[args] options: BuildOptions, service: Service) -> String {
    render(target, options.origin, options.jobs, service)
}

// Direct declarations serve as the control for equivalent grouped inputs.
#[command]
fn direct(
    #[arg] target: String,
    #[arg] origin: String,
    #[flag(short = 'j')] jobs: u16,
    service: Service,
) -> String {
    render(target, origin, jobs, service)
}

// Direct parameters accept the same declarative validation (07.03 follow-up).
#[command]
fn validated(
    #[validate(int(min = 1))]
    #[arg]
    count: u32,
) -> String {
    count.to_string()
}

fn render(target: String, origin: String, jobs: u16, service: Service) -> String {
    format!("{target}:{origin}:{jobs}:{}", service.0)
}

fn value(name: &str) -> Option<FlagInput<'static>> {
    (name == "jobs").then_some(FlagInput::Value("8"))
}

fn main() {
    let grouped_descriptor = grouped::COMMAND.__typed();
    let direct_descriptor = direct::COMMAND.__typed();
    // Only the group's metadata is flattened for comparison; the injected service does not appear.
    let grouped_metadata = grouped_descriptor.declaration().meta().inputs();
    let direct_metadata = direct_descriptor.declaration().meta().inputs();
    let InputKind::Group { members } = grouped_metadata[1].kind() else {
        panic!("missing group");
    };
    let leaves: Vec<PublicInput<'_>> = std::iter::once(grouped_metadata[0])
        .chain(members.iter().copied())
        .collect();
    assert_eq!(leaves, direct_metadata);
    assert_eq!(members[0].name().as_str(), "origin");
    assert_eq!(members[1].name().as_str(), "jobs");
    assert_eq!(grouped_metadata.len(), 2);
    // Both declarations are bound with the same inputs, and the real handler results are compared.
    let (target, group) = grouped::COMMAND
        .__parse_inputs(["dist", "src"], value)
        .unwrap();
    let actual = (grouped_descriptor.invoker().handler())(target, group, Service(3));
    let (target, origin) = direct::COMMAND
        .__parse_positionals(["dist", "src"])
        .unwrap();
    let (jobs,) = direct::COMMAND.__parse_flags(value).unwrap();
    let expected = (direct_descriptor.invoker().handler())(target, origin, jobs, Service(3));
    assert_eq!(actual, expected);
    assert_eq!(actual, "dist:src:8:3");
    // A missing group positional keeps the same usage code and field name as a direct input.
    let error = grouped::COMMAND
        .__parse_inputs(["dist"], value)
        .err()
        .unwrap();
    assert_eq!(error.exit_code(), 2);
    assert_eq!(error.message(), "missing positional argument 'origin'");
    // A bad named value fails conversion inside the group, before invocation.
    let error = grouped::COMMAND
        .__parse_inputs(["dist", "src"], |_| Some(FlagInput::Value("invalid")))
        .err()
        .unwrap();
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.message(),
        "invalid value 'invalid' for '--jobs <JOBS>': invalid digit found in string"
    );
}
