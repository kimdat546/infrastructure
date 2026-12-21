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
    } else if args.first().is_some_and(|a| a == "job") {
        #[cfg(unix)]
        {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let (report, code) = infra_finops_json::jobs::cli(&root, &args[1..]);
            let mut out = io::stdout().lock();
            if serde_json::to_writer_pretty(&mut out, &report).is_err() || writeln!(out).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::from(code)
        }
        #[cfg(not(unix))]
        {
            eprintln!("Job dispatch unavailable on this target.");
            ExitCode::FAILURE
        }
    } else if args.first().is_some_and(|a| a == "project") {
        #[cfg(not(target_arch = "wasm32"))]
        if args.len() == 4
            && args[1] == "summary"
            && args[3] == "--fixture"
            && let Some(project) = args[2].to_str()
            && let Ok(view) = infra_finops_json::project_summary::fixture_cli(project)
        {
            return print_report(&view, false);
        }
        print_report(&serde_json::json!({"error":"forbidden"}), true)
    } else if args.len() == 3
        && args[0] == "telemetry"
        && args[1] == "recovery"
        && (args[2] == "--fixture" || args[2] == "--fixture-stdin")
    {
        use infra_finops_json::telemetry_recovery::{diagnostic, fixture_report};
        use std::io::Read;

        let view = if args[2] == "--fixture" {
            fixture_report()
        } else {
            let mut input = Vec::new();
            if io::stdin().take(4097).read_to_end(&mut input).is_err() {
                input.clear();
            }
            diagnostic(&input)
        };
        print_report(&view, view["status"] != "fixture_pass")
    } else if args.first().is_some_and(|a| a == "placement") {
        let rest: Option<Vec<String>> = args[1..]
            .iter()
            .map(|a| a.to_str().map(String::from))
            .collect();
        let (report, code) = infra_finops_json::placement::cli(&rest.unwrap_or_default());
        let mut out = io::stdout().lock();
        if serde_json::to_writer_pretty(&mut out, &report).is_err() || writeln!(out).is_err() {
            return ExitCode::FAILURE;
        }
        ExitCode::from(code)
    } else if args.first().is_some_and(|a| a == "release") {
        #[cfg(unix)]
        {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let root = root.canonicalize().unwrap_or(root);
            let rest: Option<Vec<String>> = args[1..]
                .iter()
                .map(|a| a.to_str().map(String::from))
                .collect();
            match rest {
                Some(rest) if !rest.is_empty() => {
                    infra_finops_json::release_native::main(&root, &rest)
                }
                _ => {
                    println!("{}", infra_finops_json::release_native::HELP);
                    ExitCode::from(2)
                }
            }
        }
        #[cfg(not(unix))]
        {
            eprintln!("Release tool unavailable on this target.");
            ExitCode::FAILURE
        }
    } else if args.len() == 1 && args[0] == "--help" {
        println!("infra demo    Print synthetic dashboard contract v1 (offline only)");
        println!(
            "infra finops github --fixture    Print a synthetic monthly summary (offline only)"
        );
        println!("infra inventory validate    Validate local inventory and locked policies");
        println!(
            "infra finops github|cloudflare|collect --live    Read-only; prior approval required"
        );
        println!(
            "infra docker list --approved-list | discover --approved-read    Prior owner approval required"
        );
        #[cfg(unix)]
        println!("{}", infra_finops_json::jobs::USAGE);
        println!("{}", infra_finops_json::placement::USAGE);
        println!("infra telemetry recovery --fixture | --fixture-stdin    Offline P7 drill review");
        #[cfg(not(target_arch = "wasm32"))]
        println!("infra project summary minevo-web --fixture    Replay a project inventory view");
        println!(
            "infra release plan|apply|verify|rollback    M5 Worker release tool (runbooks/RELEASE.md)"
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
