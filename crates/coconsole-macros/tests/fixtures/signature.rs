use coconsole_macro_probe::signature_probe;

struct Options;
struct Arg;
type Reply = Result<String, std::io::Error>;

#[signature_probe(
    "Sync;unit;value:Positional:Arg:arg|flag:Flag:bool:flag|group:Grouped:Options:args|service:Injected:Arg:"
)]
fn sync(#[arg] mut value: Arg, #[flag] flag: bool, #[args] group: Options, service: Arg) {
    if flag {
        value = service;
    }
    let _ = (value, group);
}

#[signature_probe("Async;Reply;service:Injected:Arg:")]
async fn asynchronous(service: Arg) -> Reply {
    let _ = service;
    Ok(String::from("ok"))
}

fn main() {
    sync(Arg, true, Options, Arg);
    drop(asynchronous(Arg));
}
