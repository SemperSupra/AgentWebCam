# AgentWebCam 0.2.0-alpha.2

An attended Rust camera and local MCP server. The legacy Python app remains separate. These unsigned engineering builds do not install services. Extract the archive to a fresh folder and run from a writable directory. Remove the extracted folder to roll back. Retain your own media separately.

## Operator

Run `./agentwebcam gui --demo` for a moving synthetic color pattern without camera access. On Windows PowerShell use `.\agentwebcam.exe gui --demo`. Set an existing snapshot folder, save twice and verify two different PNG filenames. Stop the preview to release the source. Demo files start with demo-. Close the window before launching another instance.

For an authorized camera, run `./agentwebcam gui`. Select the exact source and start preview. Stop before changing source. On loss, rescan and select again. The time shown is since the worker received the frame. It cannot measure absolute sensor age. A dark frame alone does not establish signal loss. Stale previews are hidden. Snapshot requests use the next frame from the same open stream. Wait for save confirmation before stopping. The interface needs an OpenGL-capable display, X11 on Linux and Media Foundation on Windows. The desktop currently saves PNGs. Use the CLI for MP4.

## CLI

```sh
./agentwebcam --version
./agentwebcam self-test --output pattern.png
./agentwebcam self-test --video --output pattern.mp4
./agentwebcam list
./agentwebcam snap --camera "EXACT_ID_FROM_LIST" --output observation.png
./agentwebcam record --camera "EXACT_ID_FROM_LIST" --seconds 2 --output clip.mp4
```

Record only authorized scenes. OS device IDs can change or be reused after a disconnect. Never treat a Linux video node as a permanent identity. Always re-list. Keep camera names, IDs, images and paths private. Control of a target is out of scope.

The CLI stages and verifies media before publishing a new name. Use a hard-link capable filesystem and new paths. Silent clips use 10 fps for 1–10 seconds. Install FFmpeg and ffprobe separately on PATH for video only. Staged PNGs can consume hundreds of MB. Hard termination may leave staging files. Capture has per-frame timeouts but no end-to-end watchdog.

## MCP and automation

CLI operations use JSON with version 1. Check ok before consuming data. Exit 0 means success, 1 means operation failure and 2 means invalid arguments. Run `agentwebcam mcp` over local stdio for a trusted client. No network listener. Device selection is mandatory for each capture.

| Tool | Parameters | Result |
|---|---|---|
| list_cameras | none | OS IDs and names |
| capture_image | camera_id | Verified inline PNG and receipt |
| capture_sequence | camera_id, count 2–5 | Inline PNGs with a 250 ms wait between reads |
| record_video | camera_id, seconds 1–10 | Verified local MP4 receipt |

To enable recording only, set AGENTWEBCAM_RECORD_DIR to an existing absolute directory in the MCP server environment. The caller cannot supply a path. This grants no additional control of cameras or remote systems. There is one capture lock per MCP process. Running multiple processes against the same camera is unqualified.

## Verification

Run cargo test --locked, then cargo test --locked -- --include-ignored with FFmpeg on PATH. The GUI test drives egui offscreen with synthetic frames. For native acceptance, run the packaged application on a clean Windows workstation, check two same-named cameras against a changing clock, exercise disconnect during capture, permissions, busy devices, stale frames, rapid switching, cancellation and repeated teardown. Retain private evidence by opaque ID. No unattended use until accepted.
