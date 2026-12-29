#![cfg_attr(windows, windows_subsystem = "windows")]

//! Windowed-subsystem launcher for `agentwebcam.exe gui`.
//! Avoids console allocation and Windows Terminal ConPTY `0x800700e8` errors
//! when launched from Start Menu shortcuts, Explorer double-click, or `Start-Process`.

use std::process::{Command, Stdio};

fn main() {
    let Ok(me) = std::env::current_exe() else {
        std::process::exit(1);
    };
    let Some(dir) = me.parent() else {
        std::process::exit(1);
    };
    let exe_name = if cfg!(windows) {
        "agentwebcam.exe"
    } else {
        "agentwebcam"
    };
    let target = dir.join(exe_name);
    let mut cmd = Command::new(target);
    cmd.arg("gui")
        .args(std::env::args_os().skip(1))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW prevents spawning a console or Windows Terminal tab.
        cmd.creation_flags(0x0800_0000);
    }
    if cmd.spawn().is_err() {
        std::process::exit(1);
    }
}
