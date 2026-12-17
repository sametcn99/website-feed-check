use std::process::Command;

#[test]
fn version_matches_manifest() {
    let out = Command::new(env!("CARGO_BIN_EXE_website-feed-check"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        concat!("website-feed-check ", env!("CARGO_PKG_VERSION"))
    );
}
#[test]
fn json_error_hides_secrets() {
    let out = Command::new(env!("CARGO_BIN_EXE_website-feed-check"))
        .args(["--json", "https://example.com/?token=privatevalue"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(result["error"].is_string());
    assert!(!result.to_string().contains("privatevalue"));
}
#[test]
fn batch_errors_are_ordered_and_machine_readable() {
    let out = Command::new(env!("CARGO_BIN_EXE_website-feed-check"))
        .args([
            "--jsonl",
            "--concurrency",
            "2",
            "localhost",
            "http://example.org",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let body = String::from_utf8(out.stdout).unwrap();
    assert_eq!(body.lines().count(), 2);
    for line in body.lines() {
        let result: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(result["detail"]["code"], "invalid_url");
        assert_eq!(result["schema_version"], 1)
    }
}
#[test]
fn conflicting_settings_fail() {
    for flags in [
        ["--quick", "--deep"],
        ["--json", "--csv"],
        ["--concurrency", "0"],
        ["--max-requests", "0"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_website-feed-check"))
            .args(flags)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
}
