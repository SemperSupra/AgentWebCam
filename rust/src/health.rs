use super::*;
pub fn tool(name: &str) -> Result<PathBuf> {
    let local = std::env::current_exe().map_err(|_| "executable")?;
    let dir = local.parent().ok_or("executable")?;
    let filename = format!("{}{}", name, std::env::consts::EXE_SUFFIX);
    let p = dir.join(&filename);
    if p.is_file() {
        return Ok(p);
    }
    if dir.file_name().and_then(|n| n.to_str()) == Some("software")
        && dir.join("opengl32.dll").is_file()
    {
        let p = dir.parent().ok_or("executable")?.join(&filename);
        if p.is_file() {
            return Ok(p);
        }
    }
    #[cfg(not(windows))]
    if let Some(paths) = std::env::var_os("PATH") {
        for base in std::env::split_paths(&paths).filter(|p| p.is_absolute()) {
            let p = base.join(&filename);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    Err(if name == "ffmpeg" {
        "ffmpeg_missing"
    } else {
        "ffprobe_missing"
    })
}
pub fn report() -> Value {
    let ext = external::active_camera_users();
    json!({"application":env!("CARGO_PKG_VERSION"),"ffmpeg_present":tool("ffmpeg").is_ok(),"ffprobe_present":tool("ffprobe").is_ok(),"video_check":"self-test --video --output NEW.mp4","capture":"local approval per CLI/MCP request","exclusive_scope":"global kernel mutex + per home directory","actor_verified":false,"remote_input":false,"updates":"manual","external_camera_users":ext,"recording_enabled_mcp":std::env::var_os("AGENTWEBCAM_RECORD_DIR").map(PathBuf::from).is_some_and(|p|p.is_absolute()&&p.is_dir()),"sequence":[2,5],"record_seconds":[1,10]})
}
