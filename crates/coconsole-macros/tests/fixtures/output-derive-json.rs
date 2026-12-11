use ::renamed_facade::CommandOutput;

#[derive(CommandOutput, serde::Serialize)]
#[coconsole(json)]
struct Status {
    running: bool,
    version: String,
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "running: {}, version: {}", self.running, self.version)
    }
}

fn main() {
    let status = Status {
        running: true,
        version: "0.1.0".to_string(),
    };
    // JSON opt-in: capability is true and the payload is the direct
    // serialized data, with no envelope.
    assert!(<Status as CommandOutput>::JSON_CAPABLE);
    assert_eq!(
        status.render_text(),
        Some("running: true, version: 0.1.0".to_string())
    );
    assert_eq!(
        status.render_json(),
        Some("{\"running\":true,\"version\":\"0.1.0\"}".to_string())
    );
}
