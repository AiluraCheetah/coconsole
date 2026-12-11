use ::renamed_facade::CommandOutput;

#[derive(CommandOutput)]
#[coconsole(json)]
struct Status {
    running: bool,
    version: String,
}

// The JSON opt-in binds to the type's own `Serialize` implementation;
// written by hand here so the offline fixture needs only the
// already-locked `serde_core` crate, not a serde derive dependency.
impl serde_core::Serialize for Status {
    fn serialize<S>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: serde_core::Serializer,
    {
        use serde_core::ser::SerializeStruct;

        let mut state = serializer.serialize_struct("Status", 2)?;
        state.serialize_field("running", &self.running)?;
        state.serialize_field("version", &self.version)?;
        state.end()
    }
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
