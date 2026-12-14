//! Declaration-surface pass cases for `#[derive(Config)]` (#99, 07.03):
//! a flat struct with declared canonical paths and the equivalent
//! nested struct produce the same leaf metadata; `default`, `env`,
//! `validate`, and `secret` are honored through the generated code.

mod checks {
    pub fn port_nonzero(port: &u16) -> Result<(), String> {
        if *port == 0 {
            return Err("port must not be zero".to_string());
        }
        Ok(())
    }
}

#[derive(::coconsole::Config)]
struct FlatApp {
    #[config(path = "db.host")]
    host: String,
    #[config(path = "db.port", default = 5432)]
    #[validate(function = checks::port_nonzero)]
    port: u16,
    #[config(env = "APP_NAME")]
    name: String,
    #[secret]
    password: String,
}

#[derive(::coconsole::Config)]
struct DbConfig {
    host: String,
    #[config(default = 5432)]
    #[validate(function = checks::port_nonzero)]
    port: u16,
}

#[derive(::coconsole::Config)]
struct NestedApp {
    #[config(flatten)]
    db: DbConfig,
    #[config(env = "APP_NAME")]
    name: String,
    #[secret]
    password: String,
}

type Port = u16;
type TagList = Vec<String>;

struct EvenPort;

impl ::renamed_config::Validator<u16> for EvenPort {
    fn validate(&self, value: &u16, field: &str) -> Result<(), ::renamed_config::ValidationError> {
        if value.is_multiple_of(2) {
            Ok(())
        } else {
            Err(::renamed_config::ValidationError::new(
                field,
                "port must be even",
            ))
        }
    }
}

#[derive(::coconsole::Config)]
struct Limits {
    #[validate(int(min = 1, max = 65535))]
    port: u16,
    #[validate(float(min = 0.5, max = 9.99))]
    ratio: f64,
    #[validate(string(min_length = 1, max_length = 8))]
    name: String,
    #[validate(collections(min_length = 1))]
    tags: TagList,
    #[validate(int(min = 1, max = 65535))]
    alias_port: Port,
    #[validate(string(min_length = 2))]
    nickname: Option<String>,
    #[validate(int(min = 1))]
    level: Option<u16>,
    #[validate(int(min = 1), function = checks::port_nonzero)]
    both: u16,
    #[validate(custom = EvenPort)]
    even_port: u16,
    #[validate(custom = checks::port_nonzero)]
    checked_port: u16,
    grade: char,
    accepted: bool,
    #[validate(ascii)]
    code: String,
    #[validate(ip)]
    addr: String,
    #[validate(contains("-"))]
    slug: String,
}

fn limits() -> Limits {
    Limits {
        port: 8080,
        ratio: 1.5,
        name: "app".to_string(),
        tags: vec!["a".to_string()],
        alias_port: 8080,
        nickname: None,
        level: None,
        both: 9000,
        even_port: 8080,
        checked_port: 9000,
        grade: 'b',
        accepted: true,
        code: "AB-1".to_string(),
        addr: "127.0.0.1".to_string(),
        slug: "a-b".to_string(),
    }
}

fn metadata<T: ::renamed_config::Config>() -> Vec<::renamed_config::FieldMetadata> {
    T::field_metadata()
}

fn validate<T: ::renamed_config::Config>(
    value: &T,
) -> Result<(), ::renamed_config::ValidationError> {
    <T as ::renamed_config::Config>::validate(value)
}

fn main() {
    let flat = metadata::<FlatApp>();
    let nested = metadata::<NestedApp>();
    assert_eq!(flat, nested);

    let paths: Vec<&str> = flat.iter().map(|field| field.path.as_str()).collect();
    assert_eq!(paths, ["db.host", "db.port", "name", "password"]);
    assert_eq!(flat[1].env, None);
    assert!(flat[1].has_default);
    assert!(!flat[1].secret);
    assert_eq!(flat[2].env, Some("APP_NAME"));
    assert!(!flat[2].has_default);
    assert!(flat[3].secret);

    assert_eq!(FlatApp::default().port, 5432);
    assert_eq!(DbConfig::default().port, 5432);

    let ok = NestedApp {
        db: DbConfig {
            host: "localhost".to_string(),
            port: 1,
        },
        name: "app".to_string(),
        password: "pw".to_string(),
    };
    assert!(validate(&ok).is_ok(), "valid nested config must pass");

    let bad = NestedApp {
        db: DbConfig {
            host: "localhost".to_string(),
            port: 0,
        },
        name: "app".to_string(),
        password: "pw".to_string(),
    };
    let error = validate(&bad).expect_err("zero port must fail validation");
    assert_eq!(error.field(), "db.port");
    assert!(error.message().contains("zero"), "error was: {error}");

    // Generic combinable rules: each kind rejects with its path.
    assert!(validate(&limits()).is_ok(), "in-range limits must pass");

    let mut bad = limits();
    bad.port = 0;
    let error = validate(&bad).expect_err("port below min");
    assert_eq!(error.field(), "port");
    assert!(error.message().contains("lower than"), "error was: {error}");

    let mut bad = limits();
    bad.ratio = 10.0;
    let error = validate(&bad).expect_err("ratio above max");
    assert_eq!(error.field(), "ratio");
    assert!(
        error.message().contains("greater than"),
        "error was: {error}"
    );

    let mut bad = limits();
    bad.name = String::new();
    let error = validate(&bad).expect_err("empty name below min_length");
    assert_eq!(error.field(), "name");
    assert!(error.message().contains("length"), "error was: {error}");

    let mut bad = limits();
    bad.tags.clear();
    let error = validate(&bad).expect_err("empty tags below min_length");
    assert_eq!(error.field(), "tags");

    let mut bad = limits();
    bad.level = Some(0);
    let error = validate(&bad).expect_err("Some(0) below min inside Option");
    assert_eq!(error.field(), "level");

    let mut bad = limits();
    bad.alias_port = 0;
    let error = validate(&bad).expect_err("alias to u16 inferred for min rule");
    assert_eq!(error.field(), "alias_port");

    let mut bad = limits();
    bad.nickname = Some("x".to_string());
    let error = validate(&bad).expect_err("Some of length 1 below min_length 2");
    assert_eq!(error.field(), "nickname");

    let mut bad = limits();
    bad.both = 0;
    let error = validate(&bad).expect_err("rule fires before escape hatch");
    assert_eq!(error.field(), "both");
    assert!(error.message().contains("lower than"), "error was: {error}");

    // Custom Validator contract: struct and function forms.
    let mut bad = limits();
    bad.even_port = 8081;
    let error = validate(&bad).expect_err("odd port fails the custom validator");
    assert_eq!(error.field(), "even_port");
    assert!(error.message().contains("even"), "error was: {error}");

    let mut bad = limits();
    bad.checked_port = 0;
    let error = validate(&bad).expect_err("zero fails through the function adapter");
    assert_eq!(error.field(), "checked_port");
    assert!(error.message().contains("zero"), "error was: {error}");

    let mut bad = limits();
    bad.code = "héllo".to_string();
    let error = validate(&bad).expect_err("non-ascii code");
    assert_eq!(error.field(), "code");

    let mut bad = limits();
    bad.addr = "999.1.1.1".to_string();
    let error = validate(&bad).expect_err("invalid ip");
    assert_eq!(error.field(), "addr");

    let mut bad = limits();
    bad.slug = "abc".to_string();
    let error = validate(&bad).expect_err("slug without dash");
    assert_eq!(error.field(), "slug");
}
