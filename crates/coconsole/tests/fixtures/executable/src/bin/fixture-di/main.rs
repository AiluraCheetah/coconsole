//! A downstream application mixing CLI inputs with injected services.
//!
//! Constructors trace to stderr so tests can observe lazy resolution and
//! prove that help, version, and input-binding errors construct nothing.

use std::{
    fs,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use coconsole::{
    Application, Args, Commands, RegistrationError, Services, command, service, singleton,
};

mod console;

#[derive(Args)]
struct GlobalFlags {
    #[flag]
    jobs: u16,
}

type ApplicationFlags = GlobalFlags;

static CONFIG_BUILDS: AtomicUsize = AtomicUsize::new(0);
static STORE_BUILDS: AtomicUsize = AtomicUsize::new(0);

pub struct Config(u32);
pub struct Repo(u32);
pub struct Store(u32);
pub struct ReaderImpl;
pub struct Absent;
pub struct Broken;

pub trait Reader {
    fn value(&self) -> u8;
}

impl Reader for ReaderImpl {
    fn value(&self) -> u8 {
        7
    }
}

#[service]
fn config() -> Config {
    eprintln!("construct:config");
    Config(CONFIG_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
}

#[service]
fn repo(config: Config) -> Repo {
    eprintln!("construct:repo");
    Repo(config.0 + 10)
}

#[singleton]
fn store() -> Store {
    eprintln!("construct:store");
    Store(STORE_BUILDS.fetch_add(1, Ordering::SeqCst) as u32 + 1)
}

#[singleton(bind(reader = dyn Reader))]
fn reader_impl() -> ReaderImpl {
    eprintln!("construct:reader_impl");
    ReaderImpl
}

#[service]
fn label() -> String {
    eprintln!("construct:label");
    "L1".to_owned()
}

#[service]
fn broken() -> Result<Broken, &'static str> {
    eprintln!("construct:broken");
    Err("boom-constructor")
}

#[command]
fn show(
    #[globals] flags: ApplicationFlags,
    #[arg] left: u32,
    repo: Repo,
    store: Arc<Store>,
    reader_impl: Arc<ReaderImpl>,
    reader: Arc<dyn Reader>,
    label: Option<String>,
    absent: Option<Absent>,
) -> String {
    let reader_view: Arc<dyn Reader> = reader_impl.clone();
    format!(
        "{left}:{}:{}:{}:{}:{}:{}:{}\n",
        repo.0,
        store.0,
        reader.value(),
        Arc::ptr_eq(&reader, &reader_view),
        label.unwrap_or_default(),
        absent.is_none(),
        flags.jobs,
    )
}

#[command]
fn boom(#[arg] marker: String, broken: Broken) -> String {
    let _ = broken;
    fs::write(&marker, "handler ran").expect("write handler sentinel");
    "ran\n".to_owned()
}

#[command]
fn plain() -> String {
    // No trailing newline: the framework terminates native String returns.
    "plain".to_owned()
}

fn registry() -> coconsole::FrozenServices {
    let mut services = Services::new();
    services.register(config::SERVICE).unwrap();
    services.register(repo::SERVICE).unwrap();
    services.register(store::SERVICE).unwrap();
    services.register(reader_impl::SERVICE).unwrap();
    services.register(label::SERVICE).unwrap();
    services.register(broken::SERVICE).unwrap();
    services.freeze()
}

fn main() -> Result<ExitCode, RegistrationError> {
    let commands = Commands::compose(console::register)?;
    Ok(Application::new("fixture-di")
        .version(env!("CARGO_PKG_VERSION"))
        .services(registry())
        .commands(commands)?
        .run())
}
