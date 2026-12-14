use ::renamed_facade::{Args, command};

#[derive(Args)]
struct BadCompat {
    #[validate(string(min_length = 1))]
    #[arg]
    count: u16,
}

#[derive(Args)]
struct DuplicateValidate {
    #[validate(int(min = 1))]
    #[validate(int(max = 9))]
    #[arg]
    count: u16,
}

struct Service(u32);

#[command]
fn on_service(#[validate(int(min = 1))] service: Service) {}

#[command]
fn on_group(
    #[validate(int(min = 1))]
    #[args]
    group: BadCompat,
) {
}
