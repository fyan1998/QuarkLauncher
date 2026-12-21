//! The bundled helper is the only child that receives the active drive session.
use crate::common::Result;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io,
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
    },
    path::Path,
    process::{Command, Stdio},
};
use tokio::process::{Child, Command as AsyncCommand};

pub const VERSION: &str = env!("KUAKE_VERSION");

fn verify(path: &Path, digest: &str) -> Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "need-cli")?;
    let meta = file.metadata().map_err(|_| "need-cli")?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return Err("need-cli".into());
    }
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).map_err(|_| "need-cli")?;
    if format!("{:x}", hash.finalize()) != digest {
        return Err("need-cli".into());
    }
    Ok(file)
}

fn bundled() -> Result<File> {
    let exe = std::env::current_exe().map_err(|_| "need-cli")?;
    // Cargo places the test harness in <profile>/deps, one level below the sidecar.
    #[cfg(test)]
    let exe = exe.parent().ok_or("need-cli")?;
    verify(
        &exe.with_file_name("quarklauncher-kuake"),
        env!("KUAKE_SHA256"),
    )
}

pub fn available() -> bool {
    bundled().is_ok()
}

fn command(file: &File) -> Command {
    // Linux executes the verified inode even if a package update replaces the path.
    let mut cmd = Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()));
    cmd.env_clear()
        .env("KUAKE_LOAD_DOTENV", "0")
        .env("LANG", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

/// Offline diagnostic. Do not load the account store or hand the helper a session.
pub fn check_version() -> Result<()> {
    let file = bundled()?;
    let output = command(&file)
        .arg("--version")
        .output()
        .map_err(|_| "need-cli")?;
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| "cli")?;
    if !output.status.success() || reply["success"] != true || reply["data"]["version"] != VERSION {
        return Err("cli".into());
    }
    Ok(())
}

pub fn spawn(secret: &str, configure: impl FnOnce(&mut AsyncCommand)) -> Result<Child> {
    let file = bundled()?;
    let home = dirs::home_dir().ok_or("home")?;
    let mut cmd = AsyncCommand::from(command(&file));
    cmd.current_dir(&home)
        .env("KUAKE_COOKIE", secret)
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .kill_on_drop(true);
    configure(&mut cmd);
    cmd.spawn().map_err(|_| "need-cli".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[tokio::test]
    async fn starts_the_bundled_cli_through_the_transfer_process() {
        check_version().unwrap();
        let output = spawn("synthetic=session", |cmd| {
            cmd.arg("--version");
        })
        .unwrap()
        .wait_with_output()
        .await
        .unwrap();
        assert!(output.status.success());
        let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(reply["data"]["version"], VERSION);
    }

    #[test]
    fn requires_the_expected_executable_and_rejects_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quarklauncher-kuake");
        let digest = crate::common::hash(b"original");
        assert!(verify(&path, &digest).is_err());
        fs::write(&path, b"original").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(verify(&path, &digest).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(verify(&path, &digest).is_ok());
        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert!(verify(&link, &digest).is_err());
        fs::write(&path, b"modified").unwrap();
        assert!(verify(&path, &digest).is_err());
    }
}
