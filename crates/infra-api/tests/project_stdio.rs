use std::process::{Command, Stdio};

#[test]
fn project_stdio_without_origin_trust_returns_no_data() {
    let output = Command::new(env!("CARGO_BIN_EXE_infra-api"))
        .arg("--project-summary-stdio")
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"{\"error\":\"forbidden\"}\n");
}
