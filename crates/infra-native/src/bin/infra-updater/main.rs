//! Linux pilot. One serialized tick per timer, no listener, shell or remote commands.
#![forbid(unsafe_code)]
#[cfg(any(target_os = "linux", all(test, unix)))]
mod delivery;
#[cfg(target_os = "linux")]
mod pilot;
#[cfg(target_os = "linux")]
fn main() {
    if pilot::run().is_err() {
        eprintln!("Pilot failed. Inspect the local service journal.");
        std::process::exit(1);
    }
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Linux x86-64 only");
    std::process::exit(1);
}
