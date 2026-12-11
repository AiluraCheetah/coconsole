use ::renamed_facade::CommandOutput;

struct Count(u32);

impl CommandOutput for Count {
    const JSON_CAPABLE: bool = true;
}

fn main() {}
