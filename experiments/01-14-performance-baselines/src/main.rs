#![deny(unsafe_op_in_unsafe_fn)]
// Synthetic evidence only. Not framework code.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

struct CountingAllocator;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

// Delegates all pointers/layouts unchanged to System; only adds counters.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        REALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size, Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

type Error = Box<dyn std::error::Error>;

fn parse_positive(input: &str) -> Result<u64, Error> {
    let value: u64 = input.parse()?;
    if value > 0 {
        Ok(value)
    } else {
        Err("expected a positive integer".into())
    }
}

#[cfg(not(feature = "cli"))]
fn select(commands: &[String]) -> Result<(u64, u64), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [command, value, repeat] = args.as_slice() else {
        return Err("expected COMMAND VALUE REPEAT".into());
    };
    if !commands.contains(command) {
        return Err("unknown command".into());
    }
    Ok((parse_positive(value)?, parse_positive(repeat)?))
}

#[cfg(feature = "cli")]
fn select(commands: &[String]) -> Result<(u64, u64), Error> {
    use clap::{Arg, Command};
    let app = commands.iter().fold(
        Command::new("benchmark").subcommand_required(true),
        |app, name| {
            app.subcommand(
                Command::new(name.clone())
                    .arg(Arg::new("value").required(true))
                    .arg(Arg::new("repeat").required(true)),
            )
        },
    );
    let matches = app.try_get_matches()?;
    let (_, command) = matches.subcommand().ok_or("missing command")?;
    Ok((
        parse_positive(command.get_one::<String>("value").ok_or("missing value")?)?,
        parse_positive(
            command
                .get_one::<String>("repeat")
                .ok_or("missing repeat")?,
        )?,
    ))
}

#[cfg(feature = "config")]
fn weight() -> Result<u64, Error> {
    #[derive(serde::Deserialize)]
    struct Config {
        weight: u64,
    }
    Ok(toml::from_str::<Config>(black_box("weight = 3"))?.weight)
}

#[cfg(not(feature = "config"))]
fn weight() -> Result<u64, Error> {
    Ok(3)
}

fn operation(value: u64, weight: u64) -> u64 {
    value.wrapping_mul(weight)
}

#[cfg(feature = "di")]
struct Service(u64);

#[cfg(feature = "di")]
impl Service {
    fn compute(&self, value: u64) -> u64 {
        operation(value, self.0)
    }
}

fn workload(value: u64, repeat: u64) -> Result<(u64, u128), Error> {
    let weight = weight()?;
    #[cfg(feature = "di")]
    let service = Service(weight);
    let start = Instant::now();
    let mut total = 0u64;
    for i in 0..repeat {
        let input = black_box(value.wrapping_add(i));
        #[cfg(feature = "di")]
        let result = service.compute(input);
        #[cfg(not(feature = "di"))]
        let result = operation(input, weight);
        total = total.wrapping_add(black_box(result));
    }
    Ok((total, start.elapsed().as_nanos()))
}

#[cfg(feature = "async")]
fn run(value: u64, repeat: u64) -> Result<(u64, u128, usize, usize), Error> {
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    runtime.block_on(async {
        tokio::task::yield_now().await;
        let (total, elapsed) = workload(value, repeat)?;
        let (threads, rss) = process_resources()?;
        Ok((total, elapsed, threads, rss))
    })
}

#[cfg(not(feature = "async"))]
fn run(value: u64, repeat: u64) -> Result<(u64, u128, usize, usize), Error> {
    let (total, elapsed) = workload(value, repeat)?;
    let (threads, rss) = process_resources()?;
    Ok((total, elapsed, threads, rss))
}

fn process_resources() -> Result<(usize, usize), Error> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let threads = status
        .lines()
        .find_map(|line| line.strip_prefix("Threads:"))
        .ok_or("missing Threads field")?;
    let high_water = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .ok_or("missing VmHWM field")?;
    Ok((
        threads.trim().parse()?,
        high_water
            .split_whitespace()
            .next()
            .ok_or("missing VmHWM value")?
            .parse()?,
    ))
}

fn main() -> Result<(), Error> {
    let command_count = std::env::var("SPIKE_COMMANDS")?.parse::<usize>()?;
    let commands: Vec<_> = (0..command_count).map(|i| format!("command-{i}")).collect();
    let (value, repeat) = select(&commands)?;
    let (result, elapsed, threads, rss) = run(value, repeat)?;
    let (allocs, reallocs, bytes) = (
        ALLOCS.load(Relaxed),
        REALLOCS.load(Relaxed),
        BYTES.load(Relaxed),
    );
    println!(
        "{{\"checksum\":{result},\"handler_ns\":{elapsed},\"threads\":{threads},\"peak_rss_kib_at_measurement\":{rss},\"alloc_calls\":{allocs},\"realloc_calls\":{reallocs},\"requested_bytes\":{bytes}}}"
    );
    Ok(())
}
