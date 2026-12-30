//! SSH client configuration (SourceTree-style OpenSSH / Plink support).
//!
//! RuTree never implements SSH itself: it resolves a local OpenSSH (`ssh.exe`)
//! or PuTTY (`plink.exe`) executable and exports `GIT_SSH_COMMAND` /
//! `GIT_SSH_VARIANT` for every Git network operation.
use crate::process::{GitError, GitResult};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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

/// Locally detected SSH environment shown in Settings → SSH so the user can
/// see which keys/config OpenSSH will use instead of staring at blank fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LocalSshInfo {
    pub ssh_dir: Option<PathBuf>,
    pub config_file: Option<PathBuf>,
    /// Private keys found under `~/.ssh` (default key names first).
    pub keys: Vec<PathBuf>,
    /// PuTTY `.ppk` files found under `~/.ssh` or the home directory.
    pub ppk_keys: Vec<PathBuf>,
    pub openssh: Option<PathBuf>,
    pub plink: Option<PathBuf>,
}

fn scan_ssh_dir(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>, bool) {
    let mut keys = Vec::new();
    for name in [
        "id_ed25519",
        "id_ecdsa",
        "id_rsa",
        "id_dsa",
        "id_ed25519_sk",
        "id_ecdsa_sk",
    ] {
        let p = dir.join(name);
        if p.is_file() {
            keys.push(p);
        }
    }
    let mut extras = Vec::new();
    let mut ppk = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.to_ascii_lowercase().ends_with(".ppk") {
                ppk.push(p);
                continue;
            }
            if let Some(base) = name.strip_suffix(".pub") {
                if matches!(base, "known_hosts" | "authorized_keys") {
                    continue;
                }
                let priv_path = dir.join(base);
                if priv_path.is_file() && !keys.contains(&priv_path) && !extras.contains(&priv_path)
                {
                    extras.push(priv_path);
                }
            }
        }
    }
    extras.sort();
    ppk.sort();
    keys.extend(extras);
    (keys, ppk, dir.join("config").is_file())
}

/// Inspect `~/.ssh`, the home directory and the known executables on this
/// machine. Pure filesystem lookup — never spawns a process.
pub fn detect_local_ssh(git_program: Option<&Path>) -> LocalSshInfo {
    let home = dirs::home_dir();
    let ssh_dir = home.as_ref().map(|h| h.join(".ssh")).filter(|d| d.is_dir());
    let mut info = LocalSshInfo {
        ssh_dir: ssh_dir.clone(),
        ..Default::default()
    };
    if let Some(dir) = &ssh_dir {
        let (keys, ppk, has_config) = scan_ssh_dir(dir);
        info.keys = keys;
        info.ppk_keys = ppk;
        if has_config {
            info.config_file = Some(dir.join("config"));
        }
    }
    if let Some(home) = &home {
        if let Ok(entries) = fs::read_dir(home) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.extension()
                        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("ppk"))
                    && !info.ppk_keys.contains(&p)
                {
                    info.ppk_keys.push(p);
                }
            }
        }
    }
    info.ppk_keys.sort();
    let defaults = SshConfig::default();
    info.openssh = defaults.resolve_openssh(git_program);
    info.plink = defaults.resolve_plink();
    info
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Extract the host name from an SSH remote URL (`git@host:path`,
/// `ssh://user@host[:port]/path`). Non-SSH URLs and local paths return `None`.
pub fn ssh_host_from_url(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() || u.starts_with('-') {
        return None;
    }
    let host = if let Some(rest) = u.strip_prefix("ssh://") {
        let authority = rest.split('/').next().unwrap_or("");
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        if let Some(v6) = authority.strip_prefix('[') {
            v6.split(']').next().unwrap_or("")
        } else {
            authority.split(':').next().unwrap_or("")
        }
    } else if u.contains("://") {
        return None;
    } else {
        // scp-like syntax; reject Windows drive paths such as C:\repo.
        let (left, right) = u.split_once(':')?;
        if left.len() == 1 && (right.starts_with('\\') || right.starts_with('/')) {
            return None;
        }
        left.rsplit('@').next().unwrap_or(left)
    };
    valid_host(host).then(|| host.to_ascii_lowercase())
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
    fn openssh_exe(&self, git_program: Option<&Path>) -> GitResult<PathBuf> {
        let exe = self.resolve_openssh(git_program).ok_or_else(|| GitError {
            message: "未找到 OpenSSH (ssh.exe)，请在 设置 → SSH 中指定 ssh.exe 路径".into(),
        })?;
        if !exe.is_file() {
            return Err(GitError {
                message: format!("OpenSSH 可执行文件不存在: {}", exe.display()),
            });
        }
        Ok(exe)
    }
    fn plink_exe(&self) -> GitResult<PathBuf> {
        let exe = self.resolve_plink().ok_or_else(|| GitError {
            message: "未找到 PuTTY/Plink (plink.exe)，请在 设置 → SSH 中指定 plink.exe 路径".into(),
        })?;
        if !exe.is_file() {
            return Err(GitError {
                message: format!("Plink 可执行文件不存在: {}", exe.display()),
            });
        }
        Ok(exe)
    }
    fn validated_config_file(&self) -> GitResult<Option<PathBuf>> {
        let Some(cfg) = resolved(&self.config_file) else {
            return Ok(None);
        };
        if !cfg.is_file() {
            return Err(GitError {
                message: format!("SSH 配置文件不存在: {}", cfg.display()),
            });
        }
        Ok(Some(cfg))
    }
    fn validated_private_key(&self) -> GitResult<Option<PathBuf>> {
        let Some(key) = resolved(&self.private_key) else {
            return Ok(None);
        };
        if !key.is_file() {
            return Err(GitError {
                message: format!("SSH 私钥文件不存在: {}", key.display()),
            });
        }
        Ok(Some(key))
    }
    fn validated_ppk_key(&self) -> GitResult<Option<PathBuf>> {
        let Some(key) = resolved(&self.ppk_key) else {
            return Ok(None);
        };
        if !key.is_file() {
            return Err(GitError {
                message: format!("PuTTY 私钥 (.ppk) 不存在: {}", key.display()),
            });
        }
        Ok(Some(key))
    }
    /// Arguments for a real interactive-free authentication probe against
    /// `git@<host>` (no pty, batch mode, connection timeout for OpenSSH).
    fn auth_command(
        &self,
        host: &str,
        git_program: Option<&Path>,
    ) -> GitResult<(PathBuf, Vec<String>)> {
        if !valid_host(host) {
            return Err(GitError {
                message: format!("无效的 SSH 测试主机: {host}"),
            });
        }
        match self.client {
            SshClientKind::OpenSsh => {
                let exe = self.openssh_exe(git_program)?;
                let cfg = self.validated_config_file()?;
                let key = self.validated_private_key()?;
                let mut args: Vec<String> = vec![
                    "-T".into(),
                    "-o".into(),
                    "BatchMode=yes".into(),
                    "-o".into(),
                    "ConnectTimeout=15".into(),
                ];
                if self.accept_new_host {
                    args.extend(["-o".into(), "StrictHostKeyChecking=accept-new".into()]);
                }
                if let Some(cfg) = cfg {
                    args.push("-F".into());
                    args.push(cfg.to_string_lossy().into_owned());
                }
                if let Some(key) = key {
                    args.push("-i".into());
                    args.push(key.to_string_lossy().into_owned());
                    if !self.use_agent {
                        args.extend(["-o".into(), "IdentitiesOnly=yes".into()]);
                    }
                }
                args.push(format!("git@{host}"));
                Ok((exe, args))
            }
            SshClientKind::Plink => {
                let exe = self.plink_exe()?;
                let key = self.validated_ppk_key()?;
                let mut args: Vec<String> = vec!["-batch".into(), "-T".into()];
                if let Some(key) = key {
                    args.push("-i".into());
                    args.push(key.to_string_lossy().into_owned());
                }
                args.push(format!("git@{host}"));
                Ok((exe, args))
            }
        }
    }
    /// Really authenticate against `git@<host>` using the configured client,
    /// key, config file and agent settings (not merely `ssh -V`).
    /// Success is reported only when the server confirms authentication or
    /// the probe command exits successfully.
    pub fn test_auth(&self, host: &str, git_program: Option<&Path>) -> GitResult<String> {
        let host = host.trim().to_ascii_lowercase();
        let (program, args) = self.auth_command(&host, git_program)?;
        let mut cmd = Command::new(&program);
        cmd.args(&args);
        let (success, code, text) = match run_ssh_capture(cmd, Duration::from_secs(25)) {
            Ok(v) => v,
            Err(e) if e.message.starts_with("SSH 认证测试超时") => return Err(e),
            Err(e) => {
                return Err(GitError {
                    message: format!("无法运行 {}: {}", program.display(), e.message),
                })
            }
        };
        summarize_auth(&host, success, code, &text)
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

fn run_ssh_capture(mut cmd: Command, timeout: Duration) -> GitResult<(bool, Option<i32>, String)> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            if let Some(mut out) = child.stdout.take() {
                let _ = out.read_to_end(&mut stdout);
            }
            if let Some(mut err) = child.stderr.take() {
                let _ = err.read_to_end(&mut stderr);
            }
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&stdout),
                String::from_utf8_lossy(&stderr)
            );
            return Ok((status.success(), status.code(), text));
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(GitError {
                message: format!(
                    "SSH 认证测试超时（{} 秒），请检查网络连接或主机地址",
                    timeout.as_secs()
                ),
            });
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Decide whether an auth probe really succeeded. GitHub replies with a
/// friendly "successfully authenticated" banner on stderr and exit code 1
/// (shell access is intentionally denied), so output markers are checked in
/// addition to the exit status.
fn summarize_auth(
    host: &str,
    exit_success: bool,
    code: Option<i32>,
    output: &str,
) -> GitResult<String> {
    let lines: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let joined = lines.join(" ");
    let lower = joined.to_ascii_lowercase();
    let marker = lower.contains("successfully authenticated")
        || lower.contains("welcome to gitlab")
        || lower.contains("authenticated via ssh key")
        || lower.contains("authenticated using");
    if marker || exit_success {
        let detail: String = lines.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
        if detail.is_empty() {
            Ok(format!("{host}（认证成功）"))
        } else {
            Ok(format!("{host}：{detail}"))
        }
    } else {
        let detail: String = lines
            .iter()
            .rev()
            .take(3)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        if detail.is_empty() {
            Err(GitError {
                message: format!("{host}（退出码 {}，无输出）", code.unwrap_or(-1)),
            })
        } else {
            Err(GitError {
                message: format!("{host}：{detail}"),
            })
        }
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

    #[test]
    fn local_ssh_scan_finds_default_and_custom_keys_config_and_ppk() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        write_file(dir, "id_rsa");
        write_file(dir, "id_ed25519");
        write_file(dir, "id_ed25519.pub");
        write_file(dir, "work_key");
        write_file(dir, "work_key.pub");
        write_file(dir, "known_hosts");
        write_file(dir, "known_hosts.pub");
        write_file(dir, "config");
        write_file(dir, "putty.ppk");
        let (keys, ppk, has_config) = scan_ssh_dir(dir);
        let names: Vec<String> = keys
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // Default-named keys first (in OpenSSH preference order), then extras.
        assert_eq!(names, vec!["id_ed25519", "id_rsa", "work_key"]);
        assert!(ppk.iter().any(|p| p.ends_with("putty.ppk")));
        assert!(has_config);
    }

    #[test]
    fn ssh_hosts_parse_from_remote_urls() {
        assert_eq!(
            ssh_host_from_url("git@github.com:Johnny5826/RuTree.git").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            ssh_host_from_url("ssh://git@gitlab.example.com:2222/group/repo.git").as_deref(),
            Some("gitlab.example.com")
        );
        assert_eq!(
            ssh_host_from_url("user@bitbucket.org:team/repo.git").as_deref(),
            Some("bitbucket.org")
        );
        for not_ssh in [
            "https://github.com/a/b.git",
            r"C:\repos\RuTree",
            "D:/repos/RuTree",
            "../relative/repo",
            "-oProxyCommand=calc",
            "ssh://git@-bad/path",
        ] {
            assert_eq!(ssh_host_from_url(not_ssh), None, "{not_ssh}");
        }
    }

    #[test]
    fn auth_probe_reports_github_success_and_real_failures() {
        let ok = summarize_auth(
            "github.com",
            false,
            Some(1),
            "Hi Johnny5826! You've successfully authenticated, but GitHub does not provide shell access.\n",
        )
        .unwrap();
        assert!(ok.starts_with("github.com：Hi Johnny5826! You've successfully authenticated"));
        // Exit code 0 with no banner (server executed the probe) is also success.
        assert_eq!(
            summarize_auth("git.example.com", true, Some(0), "").unwrap(),
            "git.example.com（认证成功）"
        );
        let err = summarize_auth(
            "github.com",
            false,
            Some(255),
            "git@github.com: Permission denied (publickey).\r\n",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("Permission denied"), "{err}");
    }

    #[test]
    fn auth_command_targets_git_host_with_real_options() {
        let tmp = tempfile::tempdir().unwrap();
        let ssh = write_file(tmp.path(), "ssh.exe");
        let key = write_file(tmp.path(), "id_ed25519");
        let cfg = SshConfig {
            openssh_path: Some(ssh.clone()),
            private_key: Some(key.clone()),
            use_agent: false,
            ..SshConfig::default()
        };
        let (program, args) = cfg.auth_command("github.com", None).unwrap();
        assert_eq!(program, ssh);
        assert!(args.contains(&"-T".to_string()));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-o" && w[1] == "BatchMode=yes"));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-o" && w[1] == "ConnectTimeout=15"));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-o" && w[1] == "IdentitiesOnly=yes"));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-i" && w[1] == key.to_string_lossy()));
        assert_eq!(args.last().unwrap(), "git@github.com");
        assert!(cfg.auth_command("-oProxyCommand=x", None).is_err());
    }
}
