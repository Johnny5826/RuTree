//! SSH client configuration (SourceTree-style OpenSSH / Plink support).
//!
//! RuTree never implements SSH itself: it resolves a local OpenSSH (`ssh.exe`)
//! or PuTTY (`plink.exe`) executable and exports `GIT_SSH_COMMAND` /
//! `GIT_SSH_VARIANT` for every Git network operation.
use crate::process::{GitError, GitResult};
use serde::{Deserialize, Serialize};
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SshClientKind {
    #[default]
    #[serde(rename = "openssh")]
    OpenSsh,
    #[serde(rename = "plink")]
    Plink,
}
impl SshClientKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenSsh => "OpenSSH",
            Self::Plink => "PuTTY / Plink",
        }
    }
}

/// Persistent SSH preferences stored under `AppConfig::ssh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SshConfig {
    pub client: SshClientKind,
    /// Explicit OpenSSH executable; `None` auto-detects `ssh.exe`.
    pub openssh_path: Option<PathBuf>,
    /// Private key passed with `-i` (optional).
    pub private_key: Option<PathBuf>,
    /// Custom OpenSSH config passed with `-F` (optional; default `~/.ssh/config`).
    pub config_file: Option<PathBuf>,
    /// Allow the OpenSSH agent to provide identities / passphrase-protected keys.
    pub use_agent: bool,
    /// Add `-o StrictHostKeyChecking=accept-new` so an unknown host does not
    /// block a GUI process that has no console to answer the prompt.
    pub accept_new_host: bool,
    /// Explicit Plink executable; `None` auto-detects `plink.exe`.
    pub plink_path: Option<PathBuf>,
    /// PuTTY private key (`.ppk`) passed to Plink with `-i`.
    pub ppk_key: Option<PathBuf>,
}
impl Default for SshConfig {
    fn default() -> Self {
        Self {
            client: SshClientKind::OpenSsh,
            openssh_path: None,
            private_key: None,
            config_file: None,
            use_agent: true,
            accept_new_host: true,
            plink_path: None,
            ppk_key: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshInvocation {
    pub command: String,
    pub variant: &'static str,
    pub program: PathBuf,
    pub client: SshClientKind,
}

fn nonempty(p: &Option<PathBuf>) -> Option<&Path> {
    p.as_deref().filter(|p| !p.as_os_str().is_empty())
}

/// Expand a leading `~` (as in `~/.ssh/id_ed25519`) to the user's home dir.
fn expand_home(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        if let Some(home) = dirs::home_dir() {
            let rest = s[1..].trim_start_matches(['/', '\\']);
            return if rest.is_empty() {
                home
            } else {
                home.join(rest)
            };
        }
    }
    path.to_path_buf()
}

fn resolved(p: &Option<PathBuf>) -> Option<PathBuf> {
    nonempty(p).map(expand_home)
}

/// Quote a path for Git's POSIX shell (`GIT_SSH_COMMAND` is evaluated by sh,
/// even on Windows). Forward slashes avoid backslash escaping surprises.
pub fn quote_ssh_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// OpenSSH lookup order: explicit path, `RUTREE_SSH`, `PATH`, Windows'
/// built-in OpenSSH, Git for Windows' bundled OpenSSH, then program files.
pub fn openssh_candidates(git_program: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = env::var("RUTREE_SSH") {
        let q = PathBuf::from(p);
        if q.is_file() {
            v.push(q);
        }
    }
    if let Ok(path) = env::var("PATH") {
        for d in env::split_paths(&path) {
            v.push(d.join(if cfg!(windows) { "ssh.exe" } else { "ssh" }));
        }
    }
    if cfg!(windows) {
        v.push(PathBuf::from(r"C:\Windows\System32\OpenSSH\ssh.exe"));
        if let Ok(pf) = env::var("ProgramFiles") {
            v.push(PathBuf::from(&pf).join(r"Git\usr\bin\ssh.exe"));
        }
        if let Ok(pf86) = env::var("ProgramFiles(x86)") {
            v.push(PathBuf::from(&pf86).join(r"Git\usr\bin\ssh.exe"));
        }
        if let Ok(local) = env::var("LOCALAPPDATA") {
            v.push(PathBuf::from(local).join(r"Programs\Git\usr\bin\ssh.exe"));
        }
        if let Some(g) = git_program {
            let g = PathBuf::from(g.to_string_lossy().replace('\\', "/"));
            for anc in g.ancestors().skip(1) {
                v.push(anc.join("usr").join("bin").join("ssh.exe"));
            }
            if let Some(root) = g.parent().and_then(|p| p.parent()) {
                if g.components().count() > 0 {
                    v.push(root.join("bin").join("ssh.exe"));
                }
            }
        }
    } else {
        v.extend([
            PathBuf::from("/usr/bin/ssh"),
            PathBuf::from("/usr/local/bin/ssh"),
        ]);
    }
    v
}

pub fn plink_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = env::var("RUTREE_PLINK") {
        let q = PathBuf::from(p);
        if q.is_file() {
            v.push(q);
        }
    }
    if let Ok(path) = env::var("PATH") {
        for d in env::split_paths(&path) {
            v.push(d.join(if cfg!(windows) { "plink.exe" } else { "plink" }));
        }
    }
    if cfg!(windows) {
        if let Ok(pf) = env::var("ProgramFiles") {
            v.push(PathBuf::from(&pf).join(r"PuTTY\plink.exe"));
        }
        if let Ok(local) = env::var("LOCALAPPDATA") {
            v.push(PathBuf::from(local).join(r"Programs\PuTTY\plink.exe"));
        }
    }
    v
}

impl SshConfig {
    pub fn resolve_openssh(&self, git_program: Option<&Path>) -> Option<PathBuf> {
        if let Some(p) = resolved(&self.openssh_path) {
            return Some(p);
        }
        openssh_candidates(git_program)
            .into_iter()
            .find(|p| p.is_file())
    }
    pub fn resolve_plink(&self) -> Option<PathBuf> {
        if let Some(p) = resolved(&self.plink_path) {
            return Some(p);
        }
        plink_candidates().into_iter().find(|p| p.is_file())
    }
    /// Build the `GIT_SSH_COMMAND` line and `GIT_SSH_VARIANT` value.
    pub fn invocation(&self, git_program: Option<&Path>) -> GitResult<SshInvocation> {
        match self.client {
            SshClientKind::OpenSsh => {
                let exe = self.resolve_openssh(git_program).ok_or_else(|| GitError {
                    message: "未找到 OpenSSH (ssh.exe)，请在 设置 → SSH 中指定 ssh.exe 路径".into(),
                })?;
                if !exe.is_file() {
                    return Err(GitError {
                        message: format!("OpenSSH 可执行文件不存在: {}", exe.display()),
                    });
                }
                let mut parts = vec![quote_ssh_path(&exe), "-o".into(), "BatchMode=yes".into()];
                if self.accept_new_host {
                    parts.extend(["-o".into(), "StrictHostKeyChecking=accept-new".into()]);
                }
                if let Some(cfg) = resolved(&self.config_file) {
                    if !cfg.is_file() {
                        return Err(GitError {
                            message: format!("SSH 配置文件不存在: {}", cfg.display()),
                        });
                    }
                    parts.extend(["-F".into(), quote_ssh_path(&cfg)]);
                }
                if let Some(key) = resolved(&self.private_key) {
                    if !key.is_file() {
                        return Err(GitError {
                            message: format!("SSH 私钥文件不存在: {}", key.display()),
                        });
                    }
                    parts.extend(["-i".into(), quote_ssh_path(&key)]);
                    if !self.use_agent {
                        parts.extend(["-o".into(), "IdentitiesOnly=yes".into()]);
                    }
                }
                Ok(SshInvocation {
                    command: parts.join(" "),
                    variant: "ssh",
                    program: exe,
                    client: self.client,
                })
            }
            SshClientKind::Plink => {
                let exe = self.resolve_plink().ok_or_else(|| GitError {
                    message:
                        "未找到 PuTTY/Plink (plink.exe)，请在 设置 → SSH 中指定 plink.exe 路径"
                            .into(),
                })?;
                if !exe.is_file() {
                    return Err(GitError {
                        message: format!("Plink 可执行文件不存在: {}", exe.display()),
                    });
                }
                let mut parts = vec![quote_ssh_path(&exe), "-batch".into()];
                if let Some(key) = resolved(&self.ppk_key) {
                    if !key.is_file() {
                        return Err(GitError {
                            message: format!("PuTTY 私钥 (.ppk) 不存在: {}", key.display()),
                        });
                    }
                    parts.extend(["-i".into(), quote_ssh_path(&key)]);
                }
                Ok(SshInvocation {
                    command: parts.join(" "),
                    variant: "plink",
                    program: exe,
                    client: self.client,
                })
            }
        }
    }
    /// Validate the configuration and run the client's version query (`-V`).
    /// Returns a one-line summary including the resolved executable path.
    pub fn test(&self, git_program: Option<&Path>) -> GitResult<String> {
        let inv = self.invocation(git_program)?;
        let mut cmd = Command::new(&inv.program);
        cmd.arg("-V")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let out = cmd.output().map_err(|e| GitError {
            message: format!("无法运行 {}: {e}", inv.program.display()),
        })?;
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let first = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        if first.is_empty() {
            return Err(GitError {
                message: format!(
                    "{} -V 没有返回版本信息（退出码 {}）",
                    inv.program.display(),
                    out.status.code().unwrap_or(-1)
                ),
            });
        }
        if !out.status.success() && text.to_ascii_lowercase().contains("unknown option") {
            return Err(GitError {
                message: format!("{} 无法识别 -V: {first}", inv.program.display()),
            });
        }
        Ok(format!("{} — {}", first, inv.program.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_file(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, b"stub").unwrap();
        p
    }

    #[test]
    fn openssh_defaults_and_agent_options() {
        let tmp = tempfile::tempdir().unwrap();
        let ssh = write_file(tmp.path(), "ssh.exe");
        let cfg = SshConfig {
            openssh_path: Some(ssh.clone()),
            ..SshConfig::default()
        };
        let inv = cfg.invocation(None).unwrap();
        assert_eq!(inv.variant, "ssh");
        assert!(inv.command.starts_with(&quote_ssh_path(&ssh)));
        assert!(inv.command.contains("-o BatchMode=yes"));
        assert!(inv.command.contains("-o StrictHostKeyChecking=accept-new"));
        assert!(!inv.command.contains(" -i "));
        assert!(!inv.command.contains("IdentitiesOnly"));
    }

    #[test]
    fn openssh_quotes_key_and_config_with_spaces_and_quotes() {
        let tmp = tempfile::tempdir().unwrap();
        let ssh = write_file(tmp.path(), "ssh.exe");
        let key = write_file(tmp.path(), "my key's id_ed25519");
        let conf = write_file(tmp.path(), "ssh config");
        let cfg = SshConfig {
            openssh_path: Some(ssh),
            private_key: Some(key),
            config_file: Some(conf),
            use_agent: false,
            accept_new_host: false,
            ..SshConfig::default()
        };
        let inv = cfg.invocation(None).unwrap();
        assert!(!inv.command.contains("StrictHostKeyChecking"));
        assert!(inv.command.contains("-o IdentitiesOnly=yes"));
        assert!(inv.command.contains("-F '"));
        assert!(inv.command.contains("ssh config'"));
        assert!(inv.command.contains("my key'\\''s id_ed25519'"));
    }

    #[test]
    fn plink_uses_batch_and_ppk() {
        let tmp = tempfile::tempdir().unwrap();
        let plink = write_file(tmp.path(), "plink.exe");
        let ppk = write_file(tmp.path(), "key.ppk");
        let cfg = SshConfig {
            client: SshClientKind::Plink,
            plink_path: Some(plink.clone()),
            ppk_key: Some(ppk),
            ..SshConfig::default()
        };
        let inv = cfg.invocation(None).unwrap();
        assert_eq!(inv.variant, "plink");
        assert_eq!(inv.client, SshClientKind::Plink);
        assert!(inv.command.starts_with(&quote_ssh_path(&plink)));
        assert!(inv.command.contains("-batch"));
        assert!(inv.command.contains("-i '"));
        assert!(inv.command.ends_with("key.ppk'"));
    }

    #[test]
    fn missing_explicit_files_fail_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let ssh = write_file(tmp.path(), "ssh.exe");
        let cfg = SshConfig {
            openssh_path: Some(ssh.clone()),
            private_key: Some(tmp.path().join("missing-key")),
            ..SshConfig::default()
        };
        let err = cfg.invocation(None).unwrap_err().to_string();
        assert!(err.contains("私钥文件不存在"), "{err}");
        let cfg = SshConfig {
            openssh_path: Some(tmp.path().join("no-ssh.exe")),
            ..SshConfig::default()
        };
        assert!(cfg
            .invocation(None)
            .unwrap_err()
            .to_string()
            .contains("不存在"));
    }

    #[test]
    fn tilde_expands_to_home_directory() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            expand_home(Path::new("~/.ssh/id_ed25519")),
            home.join(".ssh").join("id_ed25519")
        );
        assert_eq!(
            expand_home(Path::new(r"~\.ssh\config")),
            home.join(".ssh").join("config")
        );
        assert_eq!(expand_home(Path::new("~")), home);
        assert_eq!(
            expand_home(Path::new(r"C:\keys\id")),
            PathBuf::from(r"C:\keys\id")
        );
    }

    #[test]
    fn config_round_trips_theme_system_and_ssh() {
        let cfg = SshConfig {
            client: SshClientKind::Plink,
            private_key: Some(PathBuf::from(r"C:\keys\id_ed25519")),
            use_agent: false,
            ..SshConfig::default()
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: SshConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cfg);
        let theme: crate::model::ThemeKind = serde_json::from_str("\"system\"").unwrap();
        assert_eq!(theme, crate::model::ThemeKind::System);
        let app = crate::config::AppConfig {
            ssh: cfg,
            ..Default::default()
        };
        let text = serde_json::to_string(&app).unwrap();
        let back: crate::config::AppConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back.ssh.client, SshClientKind::Plink);
        // Old configs without `ssh` still parse with defaults.
        let old: crate::config::AppConfig =
            serde_json::from_str(r#"{"bookmarks":[],"ui":{"theme":"dark"}}"#).unwrap();
        assert_eq!(old.ssh, SshConfig::default());
        assert_eq!(old.ui.theme, crate::model::ThemeKind::Dark);
    }
}
