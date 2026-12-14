//! Declaration-surface rejection cases for `#[derive(Config)]` (#99,
//! 07.03): misuse the macro can decide at expansion is a spanned
//! diagnostic on the offending tokens, never a silent misread.

#[derive(::renamed_facade::Config)]
struct UnknownOption {
    #[config(bogus = 1)]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct DuplicatePath {
    #[config(path = "db.host", path = "db.other")]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct NonStringEnv {
    #[config(env = 42)]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct EmptyEnv {
    #[config(env = "")]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct MalformedPath {
    #[config(path = "db..host")]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct SecretWithArguments {
    #[secret(enabled)]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct FlattenWithEnv {
    #[config(flatten, env = "DB_HOST")]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct TupleStruct(String);

#[derive(::renamed_facade::Config)]
struct StringValidator {
    #[validate(function = "checks::port_nonzero")]
    field: u16,
}

#[derive(::renamed_facade::Config)]
#[config(path = "db.host")]
struct ContainerConfig {
    field: String,
}

#[derive(::renamed_facade::Config)]
struct BareConfigAttribute {
    #[config]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct MinOnString {
    #[validate(int(min = 1))]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct LengthOnNumber {
    #[validate(string(min_length = 1))]
    field: u16,
}

#[derive(::renamed_facade::Config)]
struct DuplicateMin {
    #[validate(int(min = 1), int(min = 2))]
    field: u16,
}

#[derive(::renamed_facade::Config)]
struct FloatLength {
    #[validate(string(max_length = 1.5))]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct NegativeLength {
    #[validate(string(min_length = -1))]
    field: String,
}

#[derive(::renamed_facade::Config)]
struct InvertedRange {
    #[validate(int(min = 10, max = 1))]
    field: u16,
}

#[derive(::renamed_facade::Config)]
struct BadCustomValidator {
    #[validate(custom = 42)]
    field: u16,
}

#[derive(::renamed_facade::Config)]
struct MinOnBool {
    #[validate(int(min = 1))]
    field: bool,
}

#[derive(::renamed_facade::Config)]
struct BytesModeOnCollections {
    #[validate(collections(bytes_min_length = 1))]
    field: Vec<String>,
}

#[derive(::renamed_facade::Config)]
struct AsciiOnInt {
    #[validate(ascii)]
    field: u16,
}

fn main() {}
