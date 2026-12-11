use ::renamed_facade::CommandOutput;
use ::renamed_facade::__internal::{normalize_command_output, render_text};

struct Count(u32);

impl CommandOutput for Count {
    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }
}

struct JsonCount(u32);

impl CommandOutput for JsonCount {
    const JSON_CAPABLE: bool = true;

    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }

    fn render_json(&self) -> Option<String> {
        Some(format!("{{\"count\":{}}}", self.0))
    }
}

fn main() {
    // Text rendering is always available; JSON capability defaults to
    // false and is queryable on the type before any handler runs.
    assert!(!<Count as CommandOutput>::JSON_CAPABLE);
    assert!(<JsonCount as CommandOutput>::JSON_CAPABLE);
    assert_eq!(Count(3).render_json(), None);
    assert_eq!(JsonCount(3).render_json(), Some("{\"count\":3}".to_string()));

    // A text-only value renders through the single text pipeline.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = render_text(normalize_command_output(Count(3)), &mut out, &mut err).unwrap();
    assert_eq!(status, std::process::ExitCode::SUCCESS);
    assert_eq!(out, b"count: 3\n");
    assert!(err.is_empty());
}
