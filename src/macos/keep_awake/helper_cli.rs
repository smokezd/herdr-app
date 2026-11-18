use std::{path::Path, process::Command};

use anyhow::{Context, Result, bail};

const SERVICE: &str = "system/dev.herdr.lid-override";
const MANAGE: &str = include_str!("../../../scripts/macos-lid/manage.sh");
const AUTHORIZE: &str = r#"
on run argv
    set commandText to "/usr/bin/env -i /bin/bash -c " & quoted form of (item 1 of argv) & " herdr-lid"
    repeat with i from 2 to count of argv
        set commandText to commandText & " " & quoted form of (item i of argv)
    end repeat
    do shell script commandText with administrator privileges
end run
"#;

pub(crate) fn cli(args: &[String]) -> i32 {
    let action = match args {
        [action] if matches!(action.as_str(), "start" | "stop" | "status") => action,
        _ => {
            eprintln!("Usage: herdr-app lid-helper [start|stop|status]");
            return 2;
        }
    };
    if let Err(error) = run(action) {
        eprintln!("{error:#}");
        return 1;
    }
    0
}

fn service_state() -> Result<&'static str> {
    let output = Command::new("/bin/launchctl")
        .args(["print", SERVICE])
        .env("LC_ALL", "C")
        .output()
        .context("Could not check the lid helper")?;
    if output.status.code() == Some(113) {
        return Ok("stopped");
    }
    if !output.status.success() {
        bail!(
            "Could not check the lid helper: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(if stdout.lines().any(|line| line.trim() == "state = running") {
        "running"
    } else {
        "unknown"
    })
}

fn run(action: &str) -> Result<()> {
    if action == "status" {
        println!("{}", service_state()?);
        return Ok(());
    }

    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-e", AUTHORIZE, "--", MANAGE, action]);
    if action == "start" {
        if service_state()? == "running" {
            return Ok(());
        }
        let digest = option_env!("HERDR_LID_HELPER_SHA256")
            .context("This build has no bundled lid helper. Install Herdr with the macOS installer.")?;
        let exe = std::env::current_exe()?.canonicalize()?;
        let contents = exe
            .parent()
            .filter(|path| path.file_name() == Some("MacOS".as_ref()))
            .and_then(Path::parent)
            .context("Open the installed Herdr.app to start the helper.")?;
        let payload = contents.join("Resources/herdr-lid-helper");
        if !payload.is_file() {
            bail!("The helper is missing from Herdr.app. Reinstall the app.");
        }
        // This UID is passed as data and checked again by the privileged installer.
        let uid = unsafe { libc::getuid() };
        command.arg(uid.to_string()).arg(payload).arg(digest);
    }

    let output = command
        .output()
        .context("Could not open macOS administrator authorization")?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        if error.contains("(-128)") {
            bail!("Authorization cancelled.");
        }
        bail!("{}", error.trim());
    }
    let expected = if action == "start" { "running" } else { "stopped" };
    for _ in 0..20 {
        if service_state()? == expected {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    bail!("macOS did not confirm that the helper is {expected}.")
}

#[cfg(test)]
mod tests {
    #[test]
    fn helper_cli_rejects_unknown_actions_before_authorization() {
        assert_eq!(super::cli(&["restart".into()]), 2);
        assert_eq!(super::cli(&["stop".into(), "unexpected".into()]), 2);
    }
}
