use ::renamed_facade::CommandOutput;

#[derive(CommandOutput)]
#[coconsole(bogus)]
struct UnknownOption;

impl std::fmt::Display for UnknownOption {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

#[derive(CommandOutput)]
#[coconsole(json, json)]
struct DuplicateOption;

impl std::fmt::Display for DuplicateOption {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

#[derive(CommandOutput)]
#[coconsole(json = "yes")]
struct NonBooleanOption;

impl std::fmt::Display for NonBooleanOption {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

#[derive(CommandOutput)]
#[coconsole()]
struct EmptyAttribute;

impl std::fmt::Display for EmptyAttribute {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

#[derive(CommandOutput)]
#[coconsole(json)]
#[coconsole(json)]
struct DuplicateAttribute;

impl std::fmt::Display for DuplicateAttribute {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

#[derive(CommandOutput)]
struct NoDisplay;

#[derive(CommandOutput)]
#[coconsole(json)]
struct JsonWithoutSerialize;

impl std::fmt::Display for JsonWithoutSerialize {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

fn main() {}
