use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(config: &str, health: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_onekvm-protocol-rustdesk"));
    if health {
        command.arg("--health");
    }
    let mut child = command
        .args(["--config", "/dev/stdin"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(config.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn health_and_startup_reject_invalid_settings_before_opening_the_service() {
    for config in [
        r#"{"service_enabled":true,"access_control_enabled":false}"#,
        r#"{"service_enabled":true,"password":"      "}"#,
        r#"{"service_enabled":true,"port":0}"#,
        "{",
    ] {
        let health = run(config, true);
        let startup = run(config, false);
        assert_eq!(health.status.code(), Some(78));
        assert_eq!(startup.status.code(), Some(78));
        assert!(!health.stderr.is_empty());
        assert_eq!(health.stderr, startup.stderr);
    }
}

#[test]
fn health_has_no_identity_or_listener_dependency() {
    assert!(run("{}", false).status.success());
    assert!(run("{}", true).status.success());
    let configured = r#"{"service_enabled":true,"password":"example-password"}"#;
    assert!(run(configured, true).status.success());
}
