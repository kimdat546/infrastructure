#![forbid(unsafe_code)]
use std::io::{self, Write};
use std::process::ExitCode;

fn print_report(report: &serde_json::Value, partial: bool) -> ExitCode {
    let mut out = io::stdout().lock();
    if serde_json::to_writer_pretty(&mut out, report).is_err() || writeln!(out).is_err() {
        ExitCode::FAILURE
    } else if partial {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "demo" {
        let Ok(report) = infra_finops_json::dashboard::dashboard_demo() else {
            eprintln!("Demo projection failed");
            return ExitCode::FAILURE;
        };
        print_report(&report, false)
    } else if args.len() == 2 && args[0] == "inventory" && args[1] == "validate" {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        match infra_finops_json::inventory::validate_checkout(&root) {
            Ok(()) => {
                println!("Phase 1 inventory and policy checks passed (offline).");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("Inventory validation failed: {message}");
                ExitCode::FAILURE
            }
        }
    } else if args.len() == 3 && args[0] == "finops" && args[2] == "--live" {
        #[cfg(unix)]
        {
            use infra_finops_json::finops_cli::{Scope, collect_live};
            let scope = match args[1].to_str() {
                Some("github") => Scope::Github,
                Some("cloudflare") => Scope::Cloudflare,
                Some("collect") => Scope::Both,
                _ => return ExitCode::from(1),
            };
            match collect_live(scope) {
                Ok(report) => print_report(&report, report["status"] != "available"),
                Err(_) => {
                    eprintln!("FinOps configuration or collection failed; no raw error printed.");
                    ExitCode::FAILURE
                }
            }
        }
        #[cfg(not(unix))]
        {
            eprintln!("Native FinOps transport unavailable on this target.");
            ExitCode::FAILURE
        }
    } else if args.len() == 1 && args[0] == "--help" {
        println!("infra demo    Print synthetic dashboard contract v1 (offline only)");
        println!("infra inventory validate    Validate local inventory and locked policies");
        println!(
            "infra finops github|cloudflare|collect --live    Read-only; prior approval required"
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("No network requests made. Use infra --help.");
        if args.first().is_some_and(|a| a == "finops") {
            ExitCode::FAILURE
        } else {
            ExitCode::from(2)
        }
    }
}
