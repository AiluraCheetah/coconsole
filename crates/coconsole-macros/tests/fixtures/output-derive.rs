use ::renamed_facade::CommandOutput;
use ::renamed_facade::__internal::{normalize_command_output, render_text};

#[derive(CommandOutput)]
struct Count(u32);

impl std::fmt::Display for Count {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "count: {}", self.0)
    }
}

// The derive is reachable by facade path, and an explicit boolean
// spelling of the text-only default keeps the same expansion.
#[derive(::renamed_facade::CommandOutput)]
#[coconsole(json = false)]
struct ExplicitText(u32);

impl std::fmt::Display for ExplicitText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "explicit: {}", self.0)
    }
}

fn main() {
    // Bare derive: text-only, capability queryable on the type.
    assert!(!<Count as CommandOutput>::JSON_CAPABLE);
    assert!(!<ExplicitText as CommandOutput>::JSON_CAPABLE);
    assert_eq!(Count(3).render_text(), Some("count: 3".to_string()));
    assert_eq!(Count(3).render_json(), None);
    assert_eq!(ExplicitText(4).render_json(), None);

    // A derived text-only value renders through the single pipeline.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = render_text(normalize_command_output(Count(3)), &mut out, &mut err).unwrap();
    assert_eq!(status, std::process::ExitCode::SUCCESS);
    assert_eq!(out, b"count: 3\n");
    assert!(err.is_empty());
}
