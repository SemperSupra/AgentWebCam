# Camera release qualification

Decision on 2026-12-28 · Evaluate a packaged existing capture engine first. No product cutover. Track the release in [PR 2](https://github.com/SemperSupra/AgentWebCam/pull/2). Do not publish from this branch.

## Reproduce the comparison

Run `bash qualification/media-check.sh` with FFmpeg and ffprobe (Linux 7.1.6 with libx264 tested). This uses generated video only. Two distinct stills, ten decoded frames over one second, codec failure, truncated output, black image and an empty stream are exercised. The script stages output separately. It does not test the application's filesystem logic.

In a disposable checkout of [camera-mcp](https://github.com/danielmeza/camera-mcp/tree/d599a75c60f838cf3d9d66a94e2eceb53d805a4d) at that exact revision with .NET 10 SDK, ffmpeg on PATH and this directory as Q:

```sh
cp "$Q/EmptyCaptureTests.cs" tests/CameraMcp.Tests/Integration/
dotnet test tests/CameraMcp.Tests -m:1 --filter 'FullyQualifiedName~FFmpegPipelineTests|FullyQualifiedName~EmptyCaptureTests'
# Expect only EmptySourceMustFail to fail before the patch.
git apply --check "$Q/camera-mcp-empty.patch" && git apply "$Q/camera-mcp-empty.patch"
dotnet test tests/CameraMcp.Tests -m:1
```

Linux SDK 10.0.405, before patch 24 passed and one failed including device mapper cases. Real FFmpeg recorder accepted 261 bytes with no poster or video stream. Positive control recorded 15 frames. After patch 25/25 selected, 214/214 full including the added test. The guard catches empty output. It does not prove complete, current or correctly attributed video. No server deployment or upstream submission.

## Alternatives and scope

- [camera-mcp](https://github.com/danielmeza/camera-mcp) is the lead agent candidate. Device locks, bounded sequences, preview and self-contained publishing are useful. Require explicit unambiguous device IDs. Do not select device zero by default. Isolate capture from storage management, sharing and tunnels. Verify pinned FFmpeg provenance and redistribution before packaging.
- [camsnap v0.6.6](https://github.com/steipete/camsnap/tree/v0.6.6) provided the empty-output precedent. Linux build, capture and UVC package tests passed. Empty discovery returned JSON, missing device exited 1 preserving a prior file. Snap rejected --json. Windows local capture is absent. Reuse its selector and error conventions.
- [OBS](https://obsproject.com/kb/remote-control-guide) plus source screenshots and recording is a desktop candidate where OBS already owns capture. Compare source vs composed output. Avoid unrestricted scene or streaming control. [Qt Multimedia](https://doc.qt.io/qt-6/qmediacapturesession.html) is the embedded option. A Qt 6.12.1 synthetic frame input drove a preview sink and recorder together, ten timestamps at 100 ms spacing and ten frames decoded over one second.
- [go2rtc](https://github.com/AlexxIT/go2rtc/tree/master/internal/ffmpeg/device) is a possible fan-out bridge for multiple viewers. [GStreamer camerabin](https://gstreamer.freedesktop.org/documentation/camerabin/camerabin.html) is a pipeline alternative. Neither requires adopting another service for one local user.
- English and Chinese searches surfaced agent tools, German and Thai sources informed the desktop comparison, Japanese examples paired FFmpeg recording and monitoring. Documentation is discovery evidence only.

## Next release gate

On clean Windows x64 without Python or a preinstalled .NET runtime, compare the pinned self-contained candidate with the existing draft. List and bind one named device, verify actual size and frame age against a changing marker, save twice, unplug, reject stale media and reconnect without silently changing sources. Test preview contention, permission denial, unwritable destinations, cancellation, short recordings and finalization. Stage beside the destination, decode and check count and duration before replacement. Repeat through human, CLI and agent surfaces. Require stable errors and retry guidance. Verify audio separately. Keep the existing application until these journeys pass. The current Python baseline passed 20 of 21 Linux tests with PortAudio absent. No physical or unattended acceptance.

A camera is view-only. Camera PTZ and target control require separate explicit grants. Consumers must distinguish frame receipt from target acknowledgement.

## Minimal local MCP profile

After the full test run above, in the same disposable checkout:

```sh
cp "$Q/CameraOnly.cs" src/CameraMcp.Server/Program.cs
dotnet build src/CameraMcp.Server -m:1
dotnet publish src/CameraMcp.Server -c Release -r win-x64 --self-contained -p:BundleFFmpeg=false -m:1
```

This alternate host explicitly registers CameraTools, uses stdio and omits the HTTP host, tunnels, storage operations and background queue. Use a fresh checkout to restore the full server. It retains the upstream device selection behavior, including default selection, so restrict this trial to synthetic or empty hosts.

Linux MCP initialize and tools/list returned 20 tools with the original host and exactly list_cameras, capture_image, capture_video and capture_scene with this profile. On a device-free host list_cameras reported zero, and capture_image with deviceId synthetic-missing-device returned isError true without creating output. Both Windows x64 publishes produced a PE32+ executable with the .NET runtime, about 109 MiB per folder before FFmpeg. These are build checks only. The 214-test result applies to the patched original host, not this reduced profile.
