//! Isolated command metadata experiment; no proposed names or shape are stable.
use clap::{Arg, ArgAction, Command};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
struct PublicMetadata {
    declaration: &'static str,
    override_name: Option<&'static str>,
    alias: &'static str,
    help: &'static str,
    format_default: &'static str,
    formats: [&'static str; 2],
    tags: &'static str,
    mutually_exclusive: [&'static str; 2],
}

impl PublicMetadata {
    fn effective_name(&self) -> &'static str {
        self.override_name.unwrap_or(self.declaration)
    }
}

const META: PublicMetadata = PublicMetadata {
    declaration: "render-declaration",
    override_name: Some("render"),
    alias: "r",
    help: "Render an artifact",
    format_default: "text",
    formats: ["text", "summary"],
    tags: "tag",
    mutually_exclusive: ["fast", "safe"],
};

// These cannot reach the generators because those only accept PublicMetadata.
struct InvocationOnly {
    service: &'static str,
    secret: &'static str,
}

static STARTS: AtomicUsize = AtomicUsize::new(0);

fn business_start() -> InvocationOnly {
    STARTS.fetch_add(1, Ordering::Relaxed);
    InvocationOnly {
        service: "InternalService",
        secret: "evidence-sentinel",
    }
}

fn validate_tag(tag: &str) -> Result<String, String> {
    tag.starts_with("ok-")
        .then(|| tag.to_owned())
        .ok_or_else(|| "rejected by the sample custom validator".into())
}

fn parser(meta: &PublicMetadata) -> Command {
    let [a, b] = meta.mutually_exclusive;
    Command::new("poc").subcommand_required(true).subcommand(
        Command::new(meta.effective_name())
            .visible_alias(meta.alias)
            .about(meta.help)
            .arg(
                Arg::new("format")
                    .long("format")
                    .default_value(meta.format_default)
                    .value_parser(meta.formats),
            )
            .arg(
                Arg::new(meta.tags)
                    .long(meta.tags)
                    .num_args(1)
                    .action(ArgAction::Append)
                    .value_parser(validate_tag),
            )
            .arg(
                Arg::new(a)
                    .long(a)
                    .action(ArgAction::SetTrue)
                    .conflicts_with(b),
            )
            .arg(Arg::new(b).long(b).action(ArgAction::SetTrue)),
    )
}

fn completion(meta: &PublicMetadata) -> String {
    let mut bytes = Vec::new();
    clap_complete::generate(
        clap_complete::Shell::Bash,
        &mut parser(meta),
        "poc",
        &mut bytes,
    );
    String::from_utf8(bytes).expect("generated Bash is UTF-8")
}

#[cfg(feature = "json")]
fn machine(meta: &PublicMetadata) -> serde_json::Value {
    let [a, b] = meta.mutually_exclusive;
    serde_json::json!({
        "metadata_version": 1,
        "name": meta.effective_name(),
        "aliases": [meta.alias],
        "description": meta.help,
        "inputs": {
            "format": {"type": "string", "default": meta.format_default, "choices": meta.formats},
            meta.tags: {"type": "array", "minimum_count": 0, "maximum_count": null,
                "occurrence_arity": 1, "custom_validation": "not represented"},
            a: {"type": "boolean", "default": false},
            b: {"type": "boolean", "default": false}
        },
        "conflicts": [[a,b]]
    })
}

#[cfg(feature = "schema")]
fn schema(meta: &PublicMetadata) -> serde_json::Value {
    let [a, b] = meta.mutually_exclusive;
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "urn:coconsole:poc:decoded-command:v1",
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "format": {"type":"string","default":meta.format_default,"enum":meta.formats},
            meta.tags: {"type":"array","items":{"type":"string"},"minItems":0,
                "$comment":"Additional validation not represented"},
            a: {"type":"boolean","default":false},
            b: {"type":"boolean","default":false},
        },
        "not": {"required":[a,b],"properties":{a:{"const":true},b:{"const":true}}}
    })
}

fn main() {
    // These discovery names are just fixture transport, not declared CLI names.
    match std::env::args().nth(1).as_deref() {
        Some("completion-probe") => print!("{}", completion(&META)),
        #[cfg(feature = "json")]
        Some("metadata-probe") => println!("{}", machine(&META)),
        #[cfg(feature = "schema")]
        Some("schema-probe") => println!("{}", schema(&META)),
        _ => {
            let matches = parser(&META).get_matches();
            if let Some((name, _)) = matches.subcommand() {
                let private = business_start();
                assert!(!private.service.is_empty() && !private.secret.is_empty());
                println!("executed {name}");
            }
        }
    }
    eprintln!(
        "business_initializations={}",
        STARTS.load(Ordering::Relaxed)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_name_alias_default_cardinality_and_conflict() {
        let command = parser(&META);
        let defaults = command.clone().try_get_matches_from(["poc", "r"]).unwrap();
        let (name, args) = defaults.subcommand().unwrap();
        assert_eq!(name, META.effective_name());
        assert_eq!(
            args.get_one::<String>("format").unwrap(),
            META.format_default
        );
        assert!(args.get_many::<String>(META.tags).is_none());

        let with_tags = command
            .clone()
            .try_get_matches_from([
                "poc", "render", "--tag", "ok-a", "--tag", "ok-b", "--format", "summary",
            ])
            .unwrap();
        let args = with_tags.subcommand_matches(META.effective_name()).unwrap();
        assert_eq!(args.get_many::<String>(META.tags).unwrap().len(), 2);
        assert_eq!(args.get_one::<String>("format").unwrap(), "summary");

        for bad in [
            vec!["poc", "render-declaration"],
            vec!["poc", "render", "--fast", "--safe"],
            vec!["poc", "render", "--tag"],
            vec!["poc", "render", "--tag", "bad"],
            vec!["poc", "render", "--format", "xml"],
        ] {
            assert!(command.clone().try_get_matches_from(bad).is_err());
        }
    }

    #[test]
    fn help_and_completion_only_describe_public_surface() {
        let mut root = parser(&META);
        let help = root
            .find_subcommand_mut(META.effective_name())
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(
            help.contains("Render an artifact") && help.contains("--tag") && help.contains("text")
        );
        assert!(root.render_long_help().to_string().contains("[alias: r]"));
        let completion = completion(&META);
        for item in ["render", "--tag", "--format", "--fast", "--safe"] {
            assert!(completion.contains(item), "{item}");
        }
        assert!(!completion.contains(META.declaration));
        for generated in [help, completion] {
            assert!(!generated.contains("InternalService"));
            assert!(!generated.contains("evidence-sentinel"));
        }
        assert_eq!(STARTS.load(Ordering::Relaxed), 0);
    }

    #[cfg(feature = "json")]
    #[test]
    fn public_metadata_describes_the_effective_parser_not_declaration() {
        let snapshot = machine(&META);
        assert_eq!(snapshot["metadata_version"], 1);
        let name = snapshot["name"].as_str().unwrap();
        let alias = snapshot["aliases"][0].as_str().unwrap();
        assert_eq!(name, META.effective_name());
        let parsed = parser(&META).try_get_matches_from(["poc", alias]).unwrap();
        let args = parsed.subcommand_matches(name).unwrap();
        assert_eq!(
            snapshot["inputs"]["format"]["default"],
            args.get_one::<String>("format").unwrap().as_str()
        );
        assert_eq!(snapshot["inputs"]["tag"]["minimum_count"], 0);
        assert!(snapshot["inputs"]["tag"]["maximum_count"].is_null());
        assert_eq!(snapshot["inputs"]["tag"]["occurrence_arity"], 1);
        assert_eq!(
            snapshot["inputs"]["tag"]["custom_validation"],
            "not represented"
        );
        assert_eq!(
            snapshot["conflicts"][0],
            serde_json::json!(["fast", "safe"])
        );
        for omitted in [META.declaration, "InternalService", "evidence-sentinel"] {
            assert!(!snapshot.to_string().contains(omitted));
        }
        assert_eq!(STARTS.load(Ordering::Relaxed), 0);
    }

    #[cfg(feature = "schema")]
    #[test]
    fn schema_is_separate_and_does_not_promise_arbitrary_validation() {
        let model = schema(&META);
        assert_eq!(model["$id"], "urn:coconsole:poc:decoded-command:v1");
        assert_eq!(
            model["properties"]["format"]["enum"],
            serde_json::json!(["text", "summary"])
        );
        assert_eq!(
            model["not"]["required"],
            serde_json::json!(["fast", "safe"])
        );
        assert!(model["properties"]["tag"]["items"].get("pattern").is_none());
        assert_eq!(STARTS.load(Ordering::Relaxed), 0);
    }
}
