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
#[derive(Clone)]
struct Server;
fn fail(code: &'static str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(envelope(Err(code)).to_string())])
}
#[tool_router(server_handler)]
impl Server {
    #[tool(description = "List local devices. Use an exact id from this host.")]
    async fn list_cameras(&self) -> std::result::Result<CallToolResult, ErrorData> {
        Ok(tokio::task::spawn_blocking(|| match list() {
            Ok(v) => CallToolResult::structured(envelope(Ok(v))),
            Err(e) => fail(e),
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
 let im=source(&req.camera_id)?()?;
 let bytes=media::png(&im)?;
 media::verify(&bytes,&im)?;
 let report=envelope(Ok(json!({"camera":req.camera_id,"width":im.w,"height":im.h,"signal":"unknown","black":im.rgb.iter().all(|&b|b<5),"processing_ms":im.received.elapsed().as_millis()})));
 Ok(CallToolResult::success(vec![ContentBlock::text(report.to_string()),ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(bytes),"image/png")]))
 }).await.unwrap_or(Err("worker"));
        Ok(result.unwrap_or_else(fail))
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
