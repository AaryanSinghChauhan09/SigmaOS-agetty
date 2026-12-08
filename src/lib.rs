#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-agetty: terminal getty — spawns a login session on a tty.
//!
//! Real implementation: runs the system `login` program on the
//! configured tty (or serial device), prints the issue banner,
//! applies serial baud via `stty`, supports autologin (`-f`), and a
//! respawn loop so the session returns when login exits. The child
//! inherits stdin/stdout so it talks to the tty directly.

use std::fmt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

#[derive(Debug)]
pub enum GettyError {
    LoginNotFound,
    Spawn(std::io::Error),
    Wait(std::io::Error),
    InvalidTty(String),
}

impl fmt::Display for GettyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LoginNotFound => write!(f, "login program not found"),
            Self::Spawn(e) => write!(f, "failed to spawn login: {e}"),
            Self::Wait(e) => write!(f, "failed to wait on login: {e}"),
            Self::InvalidTty(t) => write!(f, "invalid tty: {t}"),
        }
    }
}

impl std::error::Error for GettyError {}

/// Getty configuration for one tty.
#[derive(Debug, Clone)]
pub struct GettyConfig {
    /// tty device name, e.g. "tty1" or "ttyS0".
    pub tty: String,
    /// Serial baud rate; applied with `stty` when set.
    pub baud: Option<u32>,
    /// Login program path (`/bin/login` or `/sbin/login`).
    pub login_program: PathBuf,
    /// Issue banner file printed before login starts.
    pub issue: Option<PathBuf>,
    /// Do not clear the screen before login.
    pub noclear: bool,
    /// Autologin username; passed to login as `-f <user>`.
    pub autologin: Option<String>,
    /// Extra arguments forwarded to login.
    pub login_args: Vec<String>,
    /// Respawn login when it exits (real getty behavior).
    pub respawn: bool,
}

impl Default for GettyConfig {
    fn default() -> Self {
        Self {
            tty: "tty1".into(),
            baud: None,
            login_program: PathBuf::from("/bin/login"),
            issue: Some(PathBuf::from("/etc/issue")),
            noclear: false,
            autologin: None,
            login_args: Vec::new(),
            respawn: true,
        }
    }
}

impl GettyConfig {
    /// Validate the configuration; fail fast on bad input.
    pub fn validate(&self) -> Result<(), GettyError> {
        let name = self.tty.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err(GettyError::InvalidTty(self.tty.clone()));
        }
        if let Some(b) = self.baud {
            if !(300..=4_000_000).contains(&b) {
                return Err(GettyError::InvalidTty(format!("bad baud {b}")));
            }
        }
        if let Some(u) = &self.autologin {
            if u.trim().is_empty()
                || !u
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            {
                return Err(GettyError::InvalidTty(format!("bad autologin user {u}")));
            }
        }
        Ok(())
    }

    /// Device path for this tty.
    pub fn device(&self) -> PathBuf {
        PathBuf::from("/dev").join(&self.tty)
    }
}

/// A running getty session.
pub struct Getty {
    pub config: GettyConfig,
    child: Option<Child>,
    pub respawn_count: u32,
}

impl Getty {
    pub fn new(config: GettyConfig) -> Result<Self, GettyError> {
        config.validate()?;
        Ok(Self {
            config,
            child: None,
            respawn_count: 0,
        })
    }

    /// Print the issue banner to stdout (best effort).
    pub fn print_issue(&self) {
        let Some(issue) = &self.config.issue else {
            return;
        };
        if let Ok(text) = std::fs::read_to_string(issue) {
            for line in text.lines() {
                println!("{line}");
            }
        }
    }

    /// Apply the configured serial baud via `stty -F <dev> <baud>`.
    /// No-op for non-serial ttys or unset baud.
    pub fn apply_baud(&self) -> Result<(), GettyError> {
        let Some(baud) = self.config.baud else {
            return Ok(());
        };
        if !self.config.tty.starts_with("ttyS") && !self.config.tty.starts_with("ttyUSB") {
            return Ok(());
        }
        let status = Command::new("stty")
            .args(["-F"])
            .arg(self.config.device())
            .arg(baud.to_string())
            .status()
            .map_err(GettyError::Spawn)?;
        if !status.success() {
            return Err(GettyError::Spawn(std::io::Error::other(format!(
                "stty failed for {}",
                self.config.device().display()
            ))));
        }
        Ok(())
    }

    /// Build the login command line for this config.
    pub fn login_argv(&self) -> Vec<String> {
        let mut argv = vec![self.config.login_program.to_string_lossy().into_owned()];
        if let Some(user) = &self.config.autologin {
            argv.push("-f".into());
            argv.push(user.clone());
        }
        argv.extend(self.config.login_args.iter().cloned());
        argv
    }

    /// Spawn the login child on the configured tty. The child inherits
    /// the process's stdio so it reads credentials from /dev/console
    /// (or the serial port the parent was started on).
    pub fn spawn(&mut self) -> Result<u32, GettyError> {
        self.config.validate()?;
        self.apply_baud()?;
        if !self.config.noclear {
            // Real getty clears the screen unless --noclear.
            print!("\x1b[2J\x1b[H");
            use std::io::Write;
            let _ = std::io::stdout().flush();
        }
        self.print_issue();

        let argv = self.login_argv();
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let child = cmd.spawn().map_err(|_| GettyError::LoginNotFound)?;
        let pid = child.id();
        self.child = Some(child);
        Ok(pid)
    }

    /// Wait for the current child; returns its exit status if any.
    pub fn poll(&mut self) -> Result<Option<std::process::ExitStatus>, GettyError> {
        match self.child.as_mut() {
            None => Ok(None),
            Some(c) => c.try_wait().map_err(GettyError::Wait),
        }
    }

    /// Block until login exits.
    pub fn wait(&mut self) -> Result<Option<std::process::ExitStatus>, GettyError> {
        match self.child.as_mut() {
            None => Ok(None),
            Some(c) => c.wait().map(Some).map_err(GettyError::Wait),
        }
    }

    /// Respawn loop: spawn, wait, repeat while `config.respawn` is set.
    /// Returns the number of sessions run.
    pub fn run(&mut self) -> Result<u32, GettyError> {
        let mut sessions = 0u32;
        loop {
            self.spawn()?;
            sessions += 1;
            self.respawn_count = sessions;
            let _ = self.wait()?;
            if !self.config.respawn {
                return Ok(sessions);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Kill the current login child, if running.
    pub fn kill(&mut self) -> Result<(), GettyError> {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        Ok(())
    }
}

impl Drop for Getty {
    fn drop(&mut self) {
        let _ = self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_valid() {
        let g = Getty::new(GettyConfig::default()).unwrap();
        assert_eq!(g.config.tty, "tty1");
        assert!(g.config.respawn);
    }

    #[test]
    fn test_invalid_tty_rejected() {
        let cfg = GettyConfig {
            tty: "../etc/passwd".into(),
            ..Default::default()
        };
        assert!(Getty::new(cfg).is_err());
    }

    #[test]
    fn test_bad_baud_rejected() {
        let cfg = GettyConfig {
            baud: Some(1),
            ..Default::default()
        };
        assert!(Getty::new(cfg).is_err());
    }

    #[test]
    fn test_bad_autologin_rejected() {
        let cfg = GettyConfig {
            autologin: Some("bad user;rm".into()),
            ..Default::default()
        };
        assert!(Getty::new(cfg).is_err());
    }

    #[test]
    fn test_login_argv_autologin() {
        let cfg = GettyConfig {
            autologin: Some("alice".into()),
            login_args: vec!["-h".into(), "host1".into()],
            ..Default::default()
        };
        let g = Getty::new(cfg).unwrap();
        let argv = g.login_argv();
        assert_eq!(argv[0], "/bin/login");
        assert_eq!(argv[1], "-f");
        assert_eq!(argv[2], "alice");
        assert_eq!(argv[3], "-h");
        assert_eq!(argv[4], "host1");
    }

    #[test]
    fn test_spawn_true_login() {
        // /bin/login exists on this system; with autologin of a bogus
        // user it exits immediately rather than blocking.
        let cfg = GettyConfig {
            tty: "tty99".into(),
            login_program: PathBuf::from("/bin/true"),
            issue: None,
            noclear: true,
            respawn: false,
            ..Default::default()
        };
        let mut g = Getty::new(cfg).unwrap();
        g.spawn().unwrap();
        let status = g.wait().unwrap().unwrap();
        assert!(status.success());
    }

    #[test]
    fn test_device_path() {
        let cfg = GettyConfig {
            tty: "ttyS0".into(),
            ..Default::default()
        };
        let g = Getty::new(cfg).unwrap();
        assert_eq!(g.config.device(), PathBuf::from("/dev/ttyS0"));
    }
}
