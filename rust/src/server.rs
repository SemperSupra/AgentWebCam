use super::*;
use base64::Engine;
use rmcp::{
    ErrorData, ServiceExt,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_router,
};
use std::sync::Mutex;
static OWNER: Mutex<()> = Mutex::new(());
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct Request {
    camera_id: String,
}
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct Recording {
    camera_id: String,
    #[schemars(range(min = 1, max = 10))]
    seconds: u32,
}
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct Sequence {
    camera_id: String,
    #[schemars(range(min = 2, max = 5))]
    count: u32,
}
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct MultiviewPlan {
    cameras: Vec<String>,
    #[serde(default)]
    match_format: bool,
    #[serde(default)]
    max_mbps: Option<f64>,
}
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct ControlSetRequest {
    camera_id: String,
    controls: controls::ControlPatch,
}
#[derive(Clone)]
struct Server;
fn fail(code: &'static str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(envelope(Err(code)).to_string())])
}
#[tool_router(server_handler)]
impl Server {
    #[tool(
        description = "Discover dependency presence, bounds and local consent requirements without opening a camera."
    )]
    async fn camera_capabilities(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::structured(envelope(Ok(health::report()))))
    }
    #[tool(description = "List local devices. Use an exact id from this host.")]
    async fn list_cameras(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(tokio::task::spawn_blocking(|| match list() {
            Ok(v) => CallToolResult::structured(envelope(Ok(v))),
            Err(e) => fail(e),
        })
        .await
        .unwrap_or_else(|_| fail("worker")))
    }
    #[tool(
        description = "Probe full read-only format capabilities (resolutions, frame-rate ranges, pixel formats) for an exact camera ID without opening a stream."
    )]
    async fn probe_camera(
        &self,
        Parameters(req): Parameters<Request>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(move || match probe_capabilities(&req.camera_id) {
                Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                Err(e) => fail(e),
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(
        description = "Negotiate a read-only multi-view plan across explicit camera specs (<id> or <id>:<W>x<H>@<fps>:<fmt>), either matching a common format or allowing cameras to vary independently."
    )]
    async fn plan_multiview(
        &self,
        Parameters(req): Parameters<MultiviewPlan>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(move || {
                match multiview::plan(&req.cameras, req.match_format, None, req.max_mbps) {
                    Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                    Err(e) => fail(e),
                }
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(
        description = "Inspect read-only USB hub, chained-hub depth, root-hub sharing, and host-controller topology for attached cameras."
    )]
    async fn usb_topology(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(|| match topology::probe_topology() {
                Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                Err(e) => fail(e),
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(description = "List persistent named vantage profiles stored on this host.")]
    async fn list_vantages(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(|| match vantages::list_profiles() {
                Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                Err(e) => fail(e),
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(
        description = "Inspect read-only OS camera/microphone privacy policies, elevation status, allowed install scopes, and active external camera users."
    )]
    async fn check_os_policies(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(|| {
                CallToolResult::structured(envelope(Ok(external::policy_report())))
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(
        description = "List all connected audio input/output endpoints (standalone and camera-paired) without opening a device."
    )]
    async fn list_audio_endpoints(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(|| match topology::list_all_audio_endpoints() {
                Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                Err(e) => fail(e),
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(
        description = "Read current hardware camera control values (PTZ, focus, exposure, white balance, image adjustments) without opening a stream."
    )]
    async fn get_camera_controls(
        &self,
        Parameters(req): Parameters<Request>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(
            tokio::task::spawn_blocking(move || match controls::read(&req.camera_id) {
                Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                Err(e) => fail(e),
            })
            .await
            .unwrap_or_else(|_| fail("worker")),
        )
    }
    #[tool(
        description = "Apply requested hardware camera controls (validates against device ranges and requires local human approval)."
    )]
    async fn set_camera_controls(
        &self,
        Parameters(req): Parameters<ControlSetRequest>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(tokio::task::spawn_blocking(move || {
            match controls::set(&req.camera_id, &req.controls, "MCP") {
                Ok(v) => CallToolResult::structured(envelope(Ok(v))),
                Err(e) => fail(e),
            }
        })
        .await
        .unwrap_or_else(|_| fail("worker")))
    }
    #[tool(description = "Return a verified PNG from one explicitly selected camera.")]
    async fn capture_image(
        &self,
        Parameters(req): Parameters<Request>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        let result=tokio::task::spawn_blocking(move||->Result<_>{
 let _guard=OWNER.try_lock().map_err(|_|"busy")?;
 let mut lease=session::Lease::request(&req.camera_id,"MCP","Return PNG to client")?;
 let im=source(&req.camera_id)?()?;
 let bytes=media::png(&im)?;
 media::verify(&bytes,&im)?;
 lease.check()?;
 let report=envelope(Ok(json!({"camera":req.camera_id,"width":im.w,"height":im.h,"signal":"unknown","black":im.rgb.iter().all(|&b|b<5),"processing_ms":im.received.elapsed().as_millis()})));
 Ok(CallToolResult::success(vec![ContentBlock::text(report.to_string()),ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(bytes),"image/png")]))
 }).await.unwrap_or(Err("worker"));
        Ok(result.unwrap_or_else(fail))
    }
    #[tool(
        description = "Capture 2 to 5 PNG frames at 250 ms intervals on a single local session."
    )]
    async fn capture_sequence(
        &self,
        Parameters(req): Parameters<Sequence>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        let result = tokio::task::spawn_blocking(move || -> Result<_> {
            if !(2..=5).contains(&req.count) {
                return Err("invalid_count");
            }
            let _guard = OWNER.try_lock().map_err(|_| "busy")?;
            let mut lease = session::Lease::request(
                &req.camera_id,
                "MCP",
                &format!("Return {} PNGs to client", req.count),
            )?;
            let mut next = source(&req.camera_id)?;
            let mut frames = Vec::with_capacity(req.count as usize);
            let mut images = Vec::with_capacity(req.count as usize);
            let mut all_black = true;
            for i in 0..req.count {
                if i > 0 {
                    std::thread::sleep(Duration::from_millis(250))
                }
                lease.check()?;
                let im = next()?;
                let bytes = media::png(&im)?;
                media::verify(&bytes, &im)?;
                let black = is_black(&im.rgb);
                all_black &= black;
                frames.push(json!({
                    "index": i,
                    "width": im.w,
                    "height": im.h,
                    "black": black,
                    "processing_ms": im.received.elapsed().as_millis(),
                }));
                images.push(ContentBlock::image(
                    base64::engine::general_purpose::STANDARD.encode(bytes),
                    "image/png",
                ));
            }
            lease.check()?;
            let report = envelope(Ok(json!({
                "camera": req.camera_id,
                "count": req.count,
                "signal": "unknown",
                "black": all_black,
                "frames": frames,
            })));
            let mut blocks = Vec::with_capacity(images.len() + 1);
            blocks.push(ContentBlock::text(report.to_string()));
            blocks.extend(images);
            Ok(CallToolResult::success(blocks))
        })
        .await
        .unwrap_or(Err("worker"));
        Ok(result.unwrap_or_else(fail))
    }
    #[tool(
        description = "Record 1 to 10 seconds locally. Requires operator-set AGENTWEBCAM_RECORD_DIR and FFmpeg."
    )]
    async fn record_video(
        &self,
        Parameters(req): Parameters<Recording>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        let result = tokio::task::spawn_blocking(move || -> Result<_> {
            if !(1..=10).contains(&req.seconds) {
                return Err("invalid_duration");
            }
            let dir = std::env::var_os("AGENTWEBCAM_RECORD_DIR")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .ok_or("recording_disabled")?;
            let _guard = OWNER.try_lock().map_err(|_| "busy")?;
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            media::capture(
                &dir.join(format!("clip-{t}.mp4")),
                req.seconds,
                &req.camera_id,
                "MCP",
            )
        })
        .await
        .unwrap_or(Err("worker"));
        Ok(match result {
            Ok(data) => CallToolResult::structured(envelope(Ok(data))),
            Err(e) => fail(e),
        })
    }
}
#[tokio::main]
pub async fn start() -> Result<()> {
    Server
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|_| "initialize")?
        .waiting()
        .await
        .map_err(|_| "transport")?;
    Ok(())
}
