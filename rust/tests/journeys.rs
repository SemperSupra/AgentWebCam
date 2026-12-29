use serde_json::Value;
use std::process::Command;
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_agentwebcam"))
}
#[test]
fn no_camera_needed() {
    let dir = tempfile::tempdir().unwrap();
    let run = || {
        cli()
            .current_dir(dir.path())
            .args(["self-test", "--output", "a.png"])
            .output()
            .unwrap()
    };
    let out = run();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["data"]["synthetic"], true);
    let path = dir.path().join("a.png");
    let before = std::fs::read(&path).unwrap();
    let out = run();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["error"],
        "exists"
    );
    assert_eq!(std::fs::read(path).unwrap(), before);
}
#[test]
fn no_encoder_no_artifact() {
    let dir = tempfile::tempdir().unwrap();
    let out = cli()
        .current_dir(dir.path())
        .env("PATH", dir.path())
        .args(["self-test", "--video", "--output", "a.mp4"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["error"],
        "ffmpeg_missing"
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}
#[test]
fn invalid_destination_before_device() {
    let out = cli()
        .args(["snap", "--camera", "missing", "--output", "wrong.txt"])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["error"],
        "invalid_output"
    );
}
#[test]
#[ignore = "requires ffmpeg and ffprobe on PATH"]
fn verified_video() {
    let dir = tempfile::tempdir().unwrap();
    let out = cli()
        .current_dir(dir.path())
        .args(["self-test", "--video", "--output", "a.mp4"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["data"]["frames"], 10);
    assert_eq!(v["data"]["duration_ms"], 1000);
}
#[test]
fn doctor_reports_security_invariants() {
    let out = cli().arg("doctor").output().unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["actor_verified"], false);
    assert_eq!(v["data"]["remote_input"], false);
    assert_eq!(v["data"]["updates"], "manual");
    assert!(v["data"]["external_camera_users"].is_array());
    assert!(
        v["data"]["exclusive_scope"]
            .as_str()
            .unwrap_or("")
            .contains("global kernel mutex")
    );
}
#[test]
fn policy_reports_local_only_and_scopes() {
    let out = cli().arg("policy").output().unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["local_only"], true);
    assert!(
        v["data"]["allowed_install_scopes"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
    assert!(v["data"]["recommended_install_scope"].is_string());
}
#[test]
fn events_stream_jsonl_on_stderr_and_clean_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let out = cli()
        .current_dir(dir.path())
        .args(["--events", "self-test", "--output", "ev.png"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout_v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(stdout_v["ok"], true);
    let stderr_text = String::from_utf8_lossy(&out.stderr);
    let mut seqs = Vec::new();
    for line in stderr_text.lines().filter(|l| !l.trim().is_empty()) {
        let ev: Value = serde_json::from_str(line).unwrap();
        assert_eq!(ev["type"], "event");
        assert_eq!(ev["version"], 1);
        seqs.push(ev["hb_seq"].as_u64().unwrap());
    }
    assert!(!seqs.is_empty());
    let mut sorted = seqs.clone();
    sorted.sort();
    assert_eq!(seqs, sorted);
}
#[test]
fn vantage_crud_roundtrip_isolated_home() {
    let home = tempfile::tempdir().unwrap();
    let run_v = |args: &[&str]| {
        cli()
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .args(args)
            .output()
            .unwrap()
    };
    let save = run_v(&[
        "vantage",
        "save",
        "--name",
        "desk",
        "--camera",
        "cam-1",
        "--match-format",
        "--max-mbps",
        "280",
    ]);
    assert!(save.status.success());
    let list1: Value = serde_json::from_slice(&run_v(&["vantage", "list"]).stdout).unwrap();
    assert_eq!(list1["data"]["count"], 1);
    let upd = run_v(&["vantage", "update", "--name", "desk", "--audio-enabled", "true"]);
    assert!(upd.status.success());
    let upd_v: Value = serde_json::from_slice(&upd.stdout).unwrap();
    assert_eq!(upd_v["data"]["profile"]["audio_enabled"], true);
    let rem = run_v(&["vantage", "remove", "--name", "desk"]);
    assert!(rem.status.success());
    let list2: Value = serde_json::from_slice(&run_v(&["vantage", "list"]).stdout).unwrap();
    assert_eq!(list2["data"]["count"], 0);
}
#[test]
fn global_stop_and_resume_isolated_home() {
    let home = tempfile::tempdir().unwrap();
    let run_h = |args: &[&str]| {
        cli()
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .args(args)
            .output()
            .unwrap()
    };
    let stop = run_h(&["stop"]);
    assert!(stop.status.success());
    let blocked = run_h(&[
        "snap",
        "--camera",
        "missing",
        "--output",
        home.path().join("no.png").to_str().unwrap(),
    ]);
    assert!(!blocked.status.success());
    let bv: Value = serde_json::from_slice(&blocked.stdout).unwrap();
    assert_eq!(bv["error"], "revoked");
    let res = run_h(&["resume"]);
    assert!(res.status.success());
    let rv: Value = serde_json::from_slice(&res.stdout).unwrap();
    assert_eq!(rv["data"]["global_stop"], false);
}
#[test]
fn multiview_rejects_invalid_format_spec_without_prompt() {
    let out = cli()
        .args(["multiview", "--camera", "cam1:1280x720@30:notafmt"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["error"], "invalid_format");
}
#[test]
fn control_set_rejects_empty_camera_id() {
    let out = cli()
        .args(["control", "set", "--camera", "   ", "--brightness", "10"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["error"], "invalid_id");
}
