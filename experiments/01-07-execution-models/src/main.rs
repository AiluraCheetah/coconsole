use poc_01_07_execution_models::trace;

fn main() -> Result<(), poc_01_07_execution_models::Error> {
    let argument = std::env::args().nth(1);
    let mode = argument.as_deref().unwrap_or("sync");
    println!("{}", trace(mode != "sync", mode == "multi")?);
    Ok(())
}
