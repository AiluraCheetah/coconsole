//! Isolated merge-engine comparison, not a production configuration API.
use serde::Deserialize;
use std::collections::BTreeMap;

pub const LAYERS: [&str; 5] = ["defaults", "user", "project", "environment", "overrides"];

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct Config {
    pub server: Server,
    pub tags: Vec<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub workers: u8,
    pub token: String,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("workers", &self.workers)
            .field("token", &"[REDACTED]")
            .finish()
    }
}

impl Config {
    fn validate(self) -> Result<Self, &'static str> {
        if self.server.port == 0 || self.server.workers == 0 {
            return Err("configuration validation failed");
        }
        Ok(self)
    }
}

pub type Provenance = BTreeMap<String, &'static str>;

pub fn source_layers(
    environment: &BTreeMap<String, String>,
    port: Option<u16>,
) -> [toml::Table; 5] {
    let defaults =
        "tags=['default']\n[server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'";
    let user = "tags=['user','discarded']\n[server]\nhost='user.example'\nworkers=2";
    let project = "tags=['project']\n[server]\nport=8100\nworkers=4";
    let mut env = toml::Table::new();
    let mut server = toml::Table::new();
    if let Some(host) = environment.get("COCO_HOST") {
        server.insert("host".into(), toml::Value::String(host.clone()));
    }
    if let Some(token) = environment.get("COCO_TOKEN") {
        server.insert("token".into(), toml::Value::String(token.clone()));
    }
    env.insert("server".into(), toml::Value::Table(server));

    let mut flags = toml::Table::new();
    if let Some(port) = port {
        flags.insert(
            "server".into(),
            toml::Value::Table(toml::Table::from_iter([(
                "port".into(),
                toml::Value::Integer(i64::from(port)),
            )])),
        );
    }
    [
        defaults.parse().unwrap(),
        user.parse().unwrap(),
        project.parse().unwrap(),
        env,
        flags,
    ]
}

fn merge(
    target: &mut toml::Table,
    incoming: toml::Table,
    at: &str,
    source: &'static str,
    origins: &mut Provenance,
) {
    for (name, value) in incoming {
        let key = if at.is_empty() {
            name.clone()
        } else {
            format!("{at}.{name}")
        };
        match value {
            toml::Value::Table(table) => {
                if !matches!(target.get(&name), Some(toml::Value::Table(_))) {
                    origins.remove(&key);
                    target.insert(name.clone(), toml::Value::Table(toml::Table::new()));
                }
                merge(
                    target.get_mut(&name).unwrap().as_table_mut().unwrap(),
                    table,
                    &key,
                    source,
                    origins,
                );
            }
            scalar_or_array => {
                let prefix = format!("{key}.");
                origins.retain(|k, _| !k.starts_with(&prefix));
                target.insert(name, scalar_or_array);
                origins.insert(key, source);
            }
        }
    }
}

pub fn lightweight(layers: [toml::Table; 5]) -> Result<(Config, Provenance), &'static str> {
    let mut result = toml::Table::new();
    let mut origins = BTreeMap::new();
    for (layer, origin) in layers.into_iter().zip(LAYERS) {
        merge(&mut result, layer, "", origin, &mut origins);
    }
    let config: Config = toml::Value::Table(result)
        .try_into()
        .map_err(|_| "invalid configuration")?;
    Ok((config.validate()?, origins))
}

#[cfg(feature = "with-figment")]
pub fn figment(layers: [toml::Table; 5]) -> Result<(Config, Provenance), &'static str> {
    use ::figment::{
        Figment, Metadata, Profile, Provider,
        providers::Serialized,
        value::{Dict, Map},
    };

    struct Layer(toml::Table, &'static str);
    impl Provider for Layer {
        fn metadata(&self) -> Metadata {
            Metadata::named(self.1)
        }

        fn data(&self) -> Result<Map<Profile, Dict>, ::figment::Error> {
            Serialized::defaults(&self.0).data()
        }
    }

    let root = layers
        .into_iter()
        .zip(LAYERS)
        .fold(Figment::new(), |f, (table, src)| f.merge(Layer(table, src)));
    let config: Config = root.extract().map_err(|_| "invalid configuration")?;
    let origins = [
        "server.host",
        "server.port",
        "server.workers",
        "server.token",
        "tags",
    ]
    .into_iter()
    .map(|path| {
        let name = root
            .find_metadata(path)
            .ok_or("missing provenance")?
            .name
            .as_ref();
        let src = LAYERS
            .into_iter()
            .find(|s| *s == name)
            .ok_or("unknown provenance")?;
        Ok((path.to_owned(), src))
    })
    .collect::<Result<_, &'static str>>()?;
    Ok((config.validate()?, origins))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layered_merge_and_validation() {
        let env = BTreeMap::from([
            ("COCO_HOST".into(), "env.example".into()),
            ("COCO_TOKEN".into(), "env-secret".into()),
        ]);
        let layers = source_layers(&env, Some(9000));
        let (typed, origins) = lightweight(layers.clone()).unwrap();
        assert_eq!(typed.server.host, "env.example");
        assert_eq!(typed.server.port, 9000);
        assert_eq!(typed.server.workers, 4);
        assert_eq!(typed.tags, ["project"]);
        assert_eq!(origins["server.token"], "environment");
        assert_eq!(origins["server.port"], "overrides");
        assert_eq!(origins["server.workers"], "project");
        assert_eq!(origins["tags"], "project");
        assert!(!format!("{typed:?}").contains("env-secret"));
        #[cfg(feature = "with-figment")]
        assert_eq!(figment(layers).unwrap(), (typed, origins));

        let bad = source_layers(&env, Some(0));
        assert_eq!(
            lightweight(bad.clone()),
            Err("configuration validation failed")
        );
        #[cfg(feature = "with-figment")]
        assert_eq!(figment(bad), Err("configuration validation failed"));

        let mut bad_type = source_layers(&env, None);
        bad_type[4] = "[server]\nport='not a port, perhaps secret'"
            .parse()
            .unwrap();
        assert_eq!(lightweight(bad_type.clone()), Err("invalid configuration"));
        #[cfg(feature = "with-figment")]
        assert_eq!(figment(bad_type), Err("invalid configuration"));
    }

    #[test]
    fn dotenv_is_only_an_injected_map() {
        // Two candidate compositions, neither normative. No environment variables are mutated.
        let dotenv = "COCO_HOST=dotenv.example";
        let (name, value) = dotenv.split_once('=').unwrap();
        let dotenv_map = BTreeMap::from([(name.to_owned(), value.to_owned())]);
        let actual_environment =
            BTreeMap::from([("COCO_HOST".into(), "current-env.example".into())]);
        let dotenv_first = dotenv_map
            .clone()
            .into_iter()
            .chain(actual_environment.clone())
            .collect();
        let environment_first = actual_environment.into_iter().chain(dotenv_map).collect();
        for (injected, expected) in [
            (&dotenv_first, "current-env.example"),
            (&environment_first, "dotenv.example"),
        ] {
            let layers = source_layers(injected, None);
            let result = lightweight(layers.clone()).unwrap();
            assert_eq!(result.0.server.host, expected);
            #[cfg(feature = "with-figment")]
            assert_eq!(figment(layers).unwrap(), result);
        }
    }
}
