use serde_json::Value;
use std::process::Command;

#[test]
fn actual_cli_returns_fixture_only_or_uniform_denial() {
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_infra"))
            .env_clear()
            .args(args)
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code(), value)
    };
    let (code, view) = run(&["project", "summary", "minevo-web", "--fixture"]);
    assert_eq!(code, Some(0));
    let expected = infra_finops_json::project_summary::fixture_cli("minevo-web").unwrap();
    assert_eq!(view, expected);
    for args in [
        vec!["project", "summary", "minevo-web"],
        vec!["project", "summary", "ngoc-blog", "--fixture"],
        vec!["project", "summary", "minevo-web", "--fixture", "--owner"],
        vec!["project", "delete", "minevo-web", "--fixture"],
    ] {
        let (code, value) = run(&args);
        assert_eq!(code, Some(2));
        assert_eq!(value, serde_json::json!({"error":"forbidden"}));
    }
}
