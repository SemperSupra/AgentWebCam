# AgentWebCam 0.2.0-alpha.1

Rust observation trial for [release tracking](https://github.com/SemperSupra/AgentWebCam/pull/2). Designed for attended use. Do not rely on it for unattended monitoring, proof of liveness or target control. The older Python application remains available separately.

## Run locally

Use agentwebcam.exe on Windows or ./agentwebcam on Linux. Run in a writable directory on a filesystem that supports hard links. Select fresh filenames each time. The first two commands below require no camera. The MP4 test requires FFmpeg and ffprobe on PATH.

```sh
agentwebcam --version
agentwebcam self-test --output pattern.png
agentwebcam self-test --video --output pattern.mp4
agentwebcam list
agentwebcam snap --camera "EXACT_ID_FROM_LIST" --output observation.png
agentwebcam record --camera "EXACT_ID_FROM_LIST" --seconds 2 --output clip.mp4
```

Only capture an authorized device and scene. Re-list after every connection change. IDs come from the OS and can be reassigned, especially /dev/videoN on Linux. Do not persist these as physical identities. Camera names, IDs, images and paths are private. No automatic fallback or automatic reacquisition. On Windows, Media Foundation and camera permissions are required.

Snapshots are PNG. The program checks the decoded pixels before creating the final name. Short MP4 clips are silent, 1–10 seconds at 10 fps. Recording stages PNGs alongside the destination, potentially hundreds of MB. FFmpeg encodes video and ffprobe checks frame count, dimensions and duration. The program refuses to overwrite an existing destination. No FFmpeg binaries are included. Hard termination may leave staging files. No whole-operation watchdog is provided. A black frame is a scene observation only. Source timestamps must advance, but absolute sensor age and actual physical identity are unverified.

## Automation

Operations emit one versioned JSON result. Exit 0 means success, 1 an operation failure and 2 an argument error with CLI usage on stderr. Check ok before consuming data. Use `agentwebcam mcp` as a local stdio process with a trusted client. Tools are list_cameras and capture_image with required camera_id. The latter returns inline PNG. No remote listener, filesystem write tool, audio, HID, PTZ or video tool. Camera ownership is serialized for MCP snapshots in one process only.

## Build and verification

Rust 1.101.0 tested. Linux build needs a C toolchain, Linux video headers and libclang. Run from this directory.

```sh
cargo build --release --locked
cargo test --locked
cargo test --locked -- --include-ignored
```

The last command also runs the external media trial. On a clean Windows x64 host without Python, verify the self-test, list, capture twice against a changing clock, then disconnect during recording. Verify no success or output on loss, explicit reselection after reconnect and preserved prior files. Check competing owners, denial, low disk space, cancellation and repeated teardown. Retain private evidence by opaque ID. An actual macOS build and camera permission test remain separate. Remove the extracted folder to roll back. No installer or settings migration.
