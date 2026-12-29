# Rust adoption and reuse decision · 28 December 2026

Use Rust for new production code. Keep the existing Python baseline and [C# comparison](https://github.com/SemperSupra/AgentWebCam/pull/4) as independent controls. Keep the KVM device boundary separate. No new service, permanent registry or shared repository until at least two implementations pass the same observation journey.

## Multilingual search and implementation comparison

English queries combined webcam MCP, local USB, native capture and Rust KVM. Japanese searches used Webカメラ 撮影 録画, Chinese 摄像头 视频采集 跨平台, German Webcam Bild aufnehmen and Thai กล้องเว็บแคม ถ่ายภาพ วิดีโอ. Many results repeated English documentation. The language passes do not represent five independent confirmations.

| Candidate | Decision |
|---|---|
| [cammcp](https://github.com/thedtvn/cammcp/tree/aaa46445b86d5de35f7ef4876dc92a8eeb0b294b) | Closest Rust agent precedent. Adopt the cameras, rmcp and PNG combination and bounded warmup. Its documented interface covers stills, not the full artifact and recording journey. Retain full OS IDs and reject ambiguity. |
| [cameras](https://docs.rs/cameras/0.3.2/cameras/) | Compile-time local backends, explicit format negotiation and frame timestamps. Disable optional network discovery. Test each backend independently. |
| [Nokhwa](https://docs.rs/nokhwa/) and [camera-rs](https://docs.rs/camera-rs/) | Alternatives if hardware trials expose format or lifecycle gaps. Compare teardown on disconnect and frame queue age before switching. |
| [A-Eyes](https://github.com/elecnix/aeyes) | Persistent warm capture may reduce latency. Defer always-open camera ownership until consent and release are visible. |
| [macOS webcam-mcp](https://github.com/marcinobel/webcam-mcp) | Device-specific control and AVFoundation reference. Avoid adding Swift to this application. |
| [RustKVM](https://github.com/Rust-KVM/rustkvm) and [openterface-rs](https://github.com/vicondoa/openterface-rs) | Study reconnect and viewer behavior. Hardware and host assumptions differ. Never infer control from viewing. |

For shared media, the receipt carries source, dimensions, frame count, requested playback duration, collection time, black-scene flag and unknown signal. A future virtual source test must distinguish guest visibility from physical-device truth with changing and frozen markers. No VM or USB observation has been demonstrated here.

## Desktop trial

From ui-trial on Linux with DejaVu Sans installed run `FONTCONFIG_FILE="$PWD/fonts.conf" cargo run --locked`. The separate manifest keeps desktop dependencies out of the CLI. This probes two different operations using the same false, true, false availability sequence. egui 0.32.3 disabled, enabled and disabled a snapshot action. Slint 1.13.1 painted the status in the expected colors offscreen. Slint's minimal renderer initially failed without a font fallback. Enabling system fonts also required selecting an available TrueType family on this host. The supplied fontconfig file applies to this process only. Neither result qualifies a physical preview. Prefer egui for the first native button and preview trial. Reassess after comparing input responsiveness, accessibility and platform support.

## Evidence scope

Nine camera tests passed on Linux including real FFmpeg, interrupted capture, no encoder, no overwrite and bad destination before device access. Extracted Linux x64 package returned two MCP tools, no cameras and an explicit error on an absent ID. Synthetic PNG and MP4 both succeeded. Windows GNU x64 release binary cross-linked with Media Foundation imports. macOS ARM64 passed cargo check only. No native Windows or Mac execution, external USB visibility or physical control acceptance.
