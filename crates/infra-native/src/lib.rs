#![forbid(unsafe_code)]
// Native storage draft only. The pure core must not depend on this crate.
#[cfg(unix)]
pub mod journal_store;

#[cfg(unix)]
pub mod durable_journal;
