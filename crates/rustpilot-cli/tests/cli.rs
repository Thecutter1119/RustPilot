use std::{
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn export_and_quit() {
    let path = std::env::temp_dir().join(format!("rp-{}.json", std::process::id()));
    let mut p = Command::new(env!("CARGO_BIN_EXE_rustpilot"))
        .args(["monitor", "--interval", "60"])
        .current_dir(path.parent().unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        p.stdin.take().unwrap(),
        "history --seconds 60\nexport --format json {}\nquit",
        path.file_name().unwrap().to_str().unwrap()
    )
    .unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.lines().any(|l| l.starts_with("[{")));
    assert!(text.contains("\"stored\":1"));
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(v[0]["seq"], 1);
    std::fs::remove_file(path).unwrap()
}
#[test]
fn invalid_interval() {
    assert!(
        !Command::new(env!("CARGO_BIN_EXE_rustpilot"))
            .args(["monitor", "--interval", "0"])
            .output()
            .unwrap()
            .status
            .success()
    )
}
