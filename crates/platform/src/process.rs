use std::path::PathBuf;
use tokio::process::Command;

// Only internal fixed-path system adapters use this constructor. It does not
// elevate privileges, change execution policy, or suppress job/error reporting.
pub(crate) fn system_command(path: PathBuf) -> Command {
    let mut command = Command::new(path);
    #[cfg(target_os = "windows")]
    {
        // Win32 CREATE_NO_WINDOW: console application has no visible console.
        command.creation_flags(0x0800_0000);
    }
    command.kill_on_drop(true);
    command
}
