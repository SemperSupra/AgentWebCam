# AgentWebCam 0.2.0-alpha.3

An attended Rust camera and local MCP server. The legacy Python app remains separate. These unsigned engineering builds do not install services. Extract the archive to a fresh folder and run from a writable directory. Remove the extracted folder to roll back. Retain your own media separately.

## Attended use

Run `agentwebcam doctor` or MCP `camera_capabilities` to check component presence and policy. Test actual video with self-test. Updates are manual. Uninstall older builds before testing. The Windows NSIS installer includes a separate software graphics entry. Use the software executable for CLI and MCP too if the native OpenGL approval window fails.

Each physical CLI or MCP capture needs a local Allow once response. No response, a denied request or missing display fails closed. The prompt shows interface, AgentWebCam process ID, requested operation and source. These do not identify a remote principal. Stop requests cooperative cancellation between frames and before publication. A blocked driver call or encoder may delay cancellation. Do not retry denied calls automatically. A device ID can be reused during approval. Recheck the physical marker. No keyboard, pointer or USB control. No global tray monitor or emergency stop across other products.

## Operator

Run `./agentwebcam gui --demo` for a moving synthetic color pattern without camera access. On Windows PowerShell use `.\agentwebcam.exe gui --demo`. Set an existing snapshot folder, save twice and verify two different PNG filenames. Stop the preview to release the source. Demo files start with demo-. Close the window before launching another instance.

For an authorized camera, run `./agentwebcam gui`. Select the exact source and start preview. Stop before changing source. On loss, rescan and select again. The time shown is since the worker received the frame. It cannot measure absolute sensor age. A dark frame alone does not establish signal loss. Stale previews are hidden. Snapshot requests use the next frame from the same open stream. Wait for save confirmation before stopping. The interface needs an OpenGL-capable display, X11 on Linux and Media Foundation on Windows. The desktop saves PNGs and two-second MP4s. Escape stops the current session. Preview may pause during recording and verification.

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

The CLI stages and verifies media before publishing a new name. Use a hard-link capable filesystem and new paths. Silent clips use 10 fps for 1–10 seconds. Installed Windows uses bundled FFmpeg and ffprobe only. Portable Linux can also use absolute PATH entries. Staged PNGs can consume hundreds of MB. Hard termination may leave staging files. Capture has per-frame timeouts but no end-to-end watchdog.

## MCP and automation

CLI operations use JSON with version 1. Check ok before consuming data. Exit 0 means success, 1 means operation failure and 2 means invalid arguments. Run `agentwebcam mcp` over local stdio for a trusted client. No network listener. Device selection is mandatory for each capture.

| Tool | Parameters | Result |
|---|---|---|
| list_cameras | none | OS IDs and names |
| capture_image | camera_id | Verified inline PNG and receipt |
| capture_sequence | camera_id, count 2–5 | Inline PNGs with a 250 ms wait between reads |
| record_video | camera_id, seconds 1–10 | Verified local MP4 receipt |

To enable recording only, set AGENTWEBCAM_RECORD_DIR to an existing absolute directory in the MCP server environment. The caller cannot supply a path. This grants no additional control of cameras or remote systems. A cooperating Alpha 3 process holds an exclusive per-home lock for physical camera operations. Other accounts, legacy builds and unrelated programs are outside this lock.

## Verification

Run cargo test --locked, then cargo test --locked -- --include-ignored with FFmpeg on PATH. The GUI test drives egui offscreen with synthetic frames. For native acceptance, run the packaged application on a clean Windows workstation, check two same-named cameras against a changing clock, exercise disconnect during capture, permissions, busy devices, stale frames, rapid switching, cancellation and repeated teardown. Retain private evidence by opaque ID. No unattended use until accepted.

## Alpha 4 CLI & MCP Additions

- `agentwebcam capabilities --camera <id>` / MCP `probe_camera`: full read-only formats, FPS ranges, pixel formats, and hardware control ranges (PTZ, focus, exposure, white balance, image adjustments).
- `agentwebcam topology [--tree]` / MCP `usb_topology`: USB hub/chained-hub/root-hub/host-controller tree with paired composite audio input/output/media endpoints.
- `agentwebcam multiview --camera <spec>... [--match-format] [--max-mbps <N>] [--output <path.png>]` / MCP `plan_multiview`: 1-click atomic consent, concurrent `barrier_latch` sync, matched or independent modes, and USB 2.0/3.0 bandwidth estimation.
- `agentwebcam vantage {save,list,show,remove}` / MCP `list_vantages`: persistent named vantage profiles surviving USB port moves via `VID_XXXX&PID_YYYY`.
- `agentwebcam control {get,set,reset} --camera <id>` / MCP `get_camera_controls` & `set_camera_controls`: read-only or range-validated consented hardware controls.
- `agentwebcam record --camera <id> --seconds <1..10> --output <path.mp4> [--audio] [--audio-device <name>]`: silent by default; explicit `--audio` discloses the paired mic in the consent prompt and muxes 48 kHz AAC.
- `agentwebcam stop` / `agentwebcam resume`: global stop signal preempting active CLI/MCP leases.
- Global `--events`: streams structured JSONL lifecycle and 1-second heartbeat events to stderr while keeping stdout a single clean JSON envelope.
- `agentwebcam policy` / MCP `check_os_policies`: read-only check of camera/microphone `HKLM`/`HKCU` privacy policies, elevation status, allowed install scopes (`per_user` vs `all_users`), `local_only: true`, and active external camera users.
- `agentwebcam audio list` / `agentwebcam audio record --device <name> --seconds <1..10> --output <path.wav>` / MCP `list_audio_endpoints`: discover and record standalone microphones (no camera required) with explicit local consent.

