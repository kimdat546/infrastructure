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
    } else if args.len() == 3
        && args[0] == "finops"
        && args[1] == "github"
        && args[2] == "--fixture"
    {
        match infra_finops_json::dashboard::github_monthly_fixture() {
            Ok(view) => print_report(&view, false),
            Err(_) => ExitCode::FAILURE,
        }
    } else if args.len() == 3
        && args[0] == "finops"
        && args[1] == "github"
        && args[2] == "--summary-check-fixture"
    {
        match infra_finops_json::dashboard::github_summary_check_fixture() {
            Ok(report) => print_report(&report, report["status"] != "ok"),
            Err(_) => ExitCode::FAILURE,
        }
    } else if args.len() == 4
        && args[0] == "finops"
        && args[1] == "github"
        && args[2] == "--summary-check-once"
    {
        #[cfg(unix)]
        {
            let report = infra_finops_json::finops_cli::check_github_summary_in_actions(
                args[3].to_str().unwrap_or_default(),
            );
            print_report(&report, report["status"] != "ok")
        }
        #[cfg(not(unix))]
        {
            ExitCode::FAILURE
        }
    } else if args.len() == 3 && args[0] == "jobs" && args[1] == "review" && args[2] == "--fixture"
    {
        print_report(&infra_finops_json::job_review::fixture_report(), false)
    } else if args.len() == 3
        && args[0] == "jobs"
        && args[1] == "receipts"
        && args[2] == "--fixture"
    {
        match infra_finops_json::job_receipts_fixture::report() {
            Some(report) => print_report(&report, false),
            None => ExitCode::FAILURE,
        }
    } else if args.len() == 3
        && args[0] == "jobs"
        && args[1] == "reconcile"
        && args[2] == "--fixture"
    {
        match infra_finops_json::job_receipts_fixture::reconciliation_report() {
            Some(report) => print_report(&report, false),
            None => ExitCode::FAILURE,
        }
    } else if args.len() == 3
        && args[0] == "machines"
        && args[1] == "health"
        && args[2] == "--fixture"
    {
        print_report(&infra_finops_json::private_health_fixture::report(), false)
    } else if args.len() == 3
        && args[0] == "releases"
        && args[1] == "review"
        && args[2] == "--fixture"
    {
        print_report(
            &infra_finops_json::release_evidence_fixture::report(),
            false,
        )
    } else if args.len() == 3
        && args[0] == "releases"
        && args[1] == "postcheck"
        && args[2] == "--fixture"
    {
        print_report(
            &infra_finops_json::release_postcheck_fixture::report(),
            false,
        )
    } else if args.len() == 3
        && args[0] == "placement"
        && args[1] == "review"
        && args[2] == "--fixture"
    {
        print_report(
            &infra_finops_json::placement_evidence_fixture::report(),
            false,
        )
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
    } else if args.len() == 3
        && args[0] == "docker"
        && ((args[1] == "list" && args[2] == "--approved-list")
            || (args[1] == "discover" && args[2] == "--approved-read"))
    {
        #[cfg(unix)]
        {
            use infra_finops_json::docker_read::{discover, list, native::Curl};
            let username = std::env::var("DOCKER_SANDBOX_USERNAME").unwrap_or_default();
            let pat = std::env::var("DOCKER_SANDBOX_PAT").unwrap_or_default();
            if args[1] == "list" {
                let r = list(&mut Curl, true, &username, &pat);
                print_report(&r, !r["error"].is_null())
            } else {
                let r = discover(&mut Curl, true, &username, &pat);
                let partial = r["status"] != "partial"
                    || ["openapi", "features", "identity_evidence"]
                        .iter()
                        .any(|k| r["endpoints"][*k]["status"] != "observed");
                print_report(&r, partial)
            }
        }
        #[cfg(not(unix))]
        {
            eprintln!("Native Docker metadata transport unavailable on this target.");
            ExitCode::FAILURE
        }
    } else if args.len() == 1 && args[0] == "--help" {
        println!("infra demo    Print synthetic dashboard contract v1 (offline only)");
        println!(
            "infra finops github --fixture    Print a synthetic monthly summary (offline only)"
        );
        println!("infra inventory validate    Validate local inventory and locked policies");
        println!("infra placement review --fixture    Review synthetic evidence (offline only)");
        println!(
            "infra releases postcheck --fixture    Check synthetic release observations (offline only)"
        );
        println!(
            "infra releases review --fixture    Check synthetic release evidence (offline only)"
        );
        println!(
            "infra machines health --fixture    Print synthetic capacity and health (offline only)"
        );
        println!("infra jobs reconcile --fixture    Compare two synthetic receipts (offline only)");
        println!(
            "infra jobs receipts --fixture    Print synthetic receipt evidence (offline only)"
        );
        println!(
            "infra jobs review --fixture    Print synthetic job review evidence (offline only)"
        );
        println!(
            "infra finops github|cloudflare|collect --live    Read-only; prior approval required"
        );
        println!(
            "infra docker list --approved-list | discover --approved-read    Prior owner approval required"
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("No network requests made. Use infra --help.");
        if args.first().is_some_and(|a| a == "finops" || a == "docker") {
            ExitCode::FAILURE
        } else {
            ExitCode::from(2)
        }
    }
}
