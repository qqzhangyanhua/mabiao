use std::process::{Command, Stdio};

use super::command::TerminalLaunchSpec;

pub trait TerminalExecutor {
    fn spawn(&self, spec: &TerminalLaunchSpec) -> Result<(), String>;
}

#[derive(Debug, Default)]
pub struct SystemTerminalExecutor;

impl TerminalExecutor for SystemTerminalExecutor {
    fn spawn(&self, spec: &TerminalLaunchSpec) -> Result<(), String> {
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = spec.working_dir.as_deref() {
            if dir.is_dir() {
                command.current_dir(dir);
            }
        }
        #[cfg(target_os = "windows")]
        apply_windows_console_flags(&mut command, &spec.program);

        command
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("启动终端失败：{error}"))
    }
}

#[cfg(target_os = "windows")]
fn apply_windows_console_flags(command: &mut Command, program: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let lower = program.to_ascii_lowercase();
    if lower.ends_with("powershell.exe")
        || lower.ends_with("pwsh.exe")
        || lower.ends_with("cmd.exe")
        || lower == "powershell"
        || lower == "pwsh"
        || lower == "cmd"
    {
        command.creation_flags(CREATE_NEW_CONSOLE);
    }
}
