#![forbid(unsafe_code)]
use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "demo" {
        let Ok(report) = infra_finops_json::dashboard::dashboard_demo() else {
            eprintln!("Demo projection failed");
            return ExitCode::FAILURE;
        };
        let mut out = io::stdout().lock();
        if serde_json::to_writer_pretty(&mut out, &report).is_err()
            || writeln!(out).is_err()
        {
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    } else if args.len() == 1 && args[0] == "--help" {
        println!("infra demo    Print synthetic dashboard contract v1 (offline only)");
        ExitCode::SUCCESS
    } else {
        eprintln!("Usage: infra demo | infra --help");
        ExitCode::from(2)
    }
}
