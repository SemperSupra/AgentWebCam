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
