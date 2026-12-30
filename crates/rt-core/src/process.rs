use crate::model::*;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError {
    pub message: String,
}
impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for GitError {}
impl From<std::io::Error> for GitError {
    fn from(e: std::io::Error) -> Self {
        Self {
            message: e.to_string(),
        }
    }
}
pub type GitResult<T> = Result<T, GitError>;
#[derive(Debug, Clone)]
pub struct Git {
    pub(crate) program: PathBuf,
    pub(crate) ssh_command: Option<String>,
    pub(crate) ssh_variant: Option<String>,
}
#[derive(Debug)]
pub(crate) struct CmdOutput {
    pub status: bool,
    pub stdout: String,
    pub stderr: String,
}
impl Git {
    pub fn discover() -> GitResult<Self> {
        if let Ok(p) = env::var("RUTREE_GIT") {
            let q = PathBuf::from(p);
            if q.is_file() {
                return Ok(Self::with_program(q));
            }
        }
        let mut candidates = Vec::new();
        if let Ok(p) = env::var("PATH") {
            for d in env::split_paths(&p) {
                candidates.push(d.join(if cfg!(windows) { "git.exe" } else { "git" }));
            }
        }
        if cfg!(windows) {
            candidates.extend([
                PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"),
                PathBuf::from(r"C:\Program Files\Git\bin\git.exe"),
                PathBuf::from(r"E:\Git\bin\git.exe"),
            ]);
            if let Ok(x) = env::var("LOCALAPPDATA") {
                candidates.push(PathBuf::from(x).join(r"Programs\Git\cmd\git.exe"));
            }
        }
        candidates
            .into_iter()
            .find(|p| p.is_file())
            .map(Self::with_program)
            .ok_or_else(|| GitError {
                message: "未找到 git 可执行文件".into(),
            })
    }
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            ssh_command: None,
            ssh_variant: None,
        }
    }
    /// Apply SSH preferences to every Git invocation made through this handle.
    /// On error the previous SSH configuration is left untouched.
    pub fn apply_ssh(&mut self, ssh: &crate::ssh::SshConfig) -> GitResult<()> {
        let inv = ssh.invocation(Some(&self.program))?;
        self.ssh_command = Some(inv.command);
        self.ssh_variant = Some(inv.variant.to_string());
        Ok(())
    }
    pub fn ssh_command(&self) -> Option<&str> {
        self.ssh_command.as_deref()
    }
    pub fn ssh_variant(&self) -> Option<&str> {
        self.ssh_variant.as_deref()
    }
    pub fn program(&self) -> &Path {
        &self.program
    }
    pub fn version(&self) -> GitResult<String> {
        let o = self.run(None, &["--version".into()])?;
        if o.status {
            Ok(o.stdout.trim().to_string())
        } else {
            Err(GitError {
                message: o.output(),
            })
        }
    }
    pub(crate) fn run(&self, cwd: Option<&Path>, args: &[String]) -> GitResult<CmdOutput> {
        self.run_env(cwd, args, &[])
    }
    /// Run git with extra environment variables (used by demo generation to pin dates).
    pub(crate) fn run_env(
        &self,
        cwd: Option<&Path>,
        args: &[String],
        envs: &[(&str, &str)],
    ) -> GitResult<CmdOutput> {
        let mut c = Command::new(&self.program);
        // Always disable path quoting (octal escapes break non-ASCII paths) and
        // configuration order for every invocation.
        c.arg("-c")
            .arg("core.quotepath=false")
            .arg("-c")
            .arg("color.ui=false")
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .env("GIT_PAGER", "cat")
            .env("PAGER", "cat")
            .env("GIT_EXTERNAL_DIFF", "")
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .env("GIT_OPTIONAL_LOCKS", "0")
            // Treat every repository-relative path as a literal pathspec: file
            // names such as `pages/[id].tsx` or `[ab].txt` must never expand as
            // globs or pathspec magic when staging, discarding or diffing.
            .env("GIT_LITERAL_PATHSPECS", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // RuTree's release binary is a GUI-subsystem process and owns no console.
        // Without CREATE_NO_WINDOW every `git.exe` invocation would make Windows
        // open a fresh console window (the "black boxes" flashing on refresh,
        // staging, selecting commits, etc.). Keep all Git children invisible.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        for (k, v) in envs {
            c.env(k, v);
        }
        // Let Git route ssh:// and scp-like remotes through the configured
        // OpenSSH / Plink client (including key, config and agent options).
        if let Some(cmd) = &self.ssh_command {
            c.env("GIT_SSH_COMMAND", cmd);
        }
        if let Some(variant) = &self.ssh_variant {
            c.env("GIT_SSH_VARIANT", variant);
        }
        if let Some(d) = cwd {
            c.current_dir(d);
        }
        let out = c.output()?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        Ok(CmdOutput {
            status: out.status.success(),
            stdout,
            stderr,
        })
    }
    pub(crate) fn repo_root(&self, path: &Path) -> GitResult<PathBuf> {
        if !path.exists() {
            return Err(GitError {
                message: format!("路径不存在: {}", path.display()),
            });
        }
        let path = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let a = vec![
            "-C".into(),
            path.to_string_lossy().into_owned(),
            "rev-parse".into(),
            "--show-toplevel".into(),
        ];
        let o = self.run(None, &a)?;
        if !o.status {
            let fallback = self.run(
                None,
                &[
                    "-C".into(),
                    path.to_string_lossy().into_owned(),
                    "rev-parse".into(),
                    "--git-dir".into(),
                ],
            )?;
            if fallback.status {
                return Ok(canonical_path(path));
            }
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        Ok(PathBuf::from(o.stdout.trim()))
    }
    pub(crate) fn repo_cmd(&self, path: &Path, args: &[String]) -> GitResult<CmdOutput> {
        let root = self.repo_root(path)?;
        self.run(Some(&root), args)
    }
    pub(crate) fn outcome(
        &self,
        path: &Path,
        args: &[String],
        summary: &str,
    ) -> GitResult<OpOutcome> {
        let o = self.repo_cmd(path, args)?;
        let output = o.output();
        let conflicts = if o.status {
            Vec::new()
        } else {
            self.conflict_paths(path).unwrap_or_default()
        };
        Ok(OpOutcome {
            ok: o.status,
            summary: if o.status {
                summary.into()
            } else if !conflicts.is_empty() {
                format!(
                    "存在合并冲突（{} 个文件），请解决后提交或中止操作",
                    conflicts.len()
                )
            } else {
                failure_summary(&o)
            },
            output,
            conflicts,
        })
    }
    pub(crate) fn conflict_paths(&self, path: &Path) -> GitResult<Vec<String>> {
        let o = self.repo_cmd(path, &["status".into(), "--porcelain=v1".into()])?;
        let mut v = Vec::new();
        for l in o.stdout.lines() {
            if l.len() >= 3 && matches!(&l[..2], "UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD") {
                v.push(l[3..].trim().replace('\\', "/"));
            }
        }
        Ok(v)
    }
}
impl CmdOutput {
    pub(crate) fn output(&self) -> String {
        if self.stderr.is_empty() {
            self.stdout.clone()
        } else if self.stdout.is_empty() {
            self.stderr.clone()
        } else {
            format!("{}\n{}", self.stdout, self.stderr)
        }
    }
}
pub(crate) fn first_line(s: &str) -> String {
    s.lines()
        .find(|x| !x.trim().is_empty())
        .unwrap_or("git 操作失败")
        .trim()
        .to_string()
}
/// Pick the most useful one-line failure message. `git merge`/`rebase` print
/// progress on stdout before the `CONFLICT` / `fatal:` / `error:` line on stderr,
/// so prefer explicit error lines over the first non-empty line.
pub(crate) fn failure_summary(o: &CmdOutput) -> String {
    let pick = |text: &str, needles: &[&str]| -> Option<String> {
        text.lines()
            .map(str::trim)
            .find(|l| {
                !l.is_empty()
                    && needles
                        .iter()
                        .any(|n| l.to_ascii_lowercase().contains(&n.to_ascii_lowercase()))
            })
            .map(str::to_string)
    };
    let needles = [
        "fatal:",
        "error:",
        "conflict",
        "failed",
        "rejected",
        "cannot",
        "not possible",
        "no such",
    ];
    pick(&o.stderr, &needles)
        .or_else(|| pick(&o.stdout, &needles))
        .or_else(|| {
            o.stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
        })
        .or_else(|| {
            o.stdout
                .lines()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
        })
        .unwrap_or_else(|| "git 操作失败".into())
}
pub(crate) fn clean_error(o: &CmdOutput) -> String {
    first_line(&o.output())
}
pub(crate) fn reject_arg(s: &str) -> GitResult<()> {
    if s.is_empty() {
        Err(GitError {
            message: "参数不能为空".into(),
        })
    } else if s.starts_with('-') {
        Err(GitError {
            message: "参数不能以 - 开头".into(),
        })
    } else {
        Ok(())
    }
}
/// Strip the Windows verbatim (`\\?\`) prefix that `fs::canonicalize` adds.
/// Git rejects verbatim paths on the command line and they must never reach the UI.
pub(crate) fn strip_verbatim(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{}", rest));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    p
}
/// Canonicalize when possible and remove Windows verbatim prefixes.
pub(crate) fn canonical_path(p: &Path) -> PathBuf {
    strip_verbatim(std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()))
}
pub(crate) fn norm_path(s: &str) -> String {
    s.replace('\\', "/").trim_start_matches("./").to_string()
}
pub(crate) fn path_arg(p: &str) -> String {
    norm_path(p)
}
pub(crate) fn parse_i64(s: Option<&str>) -> i64 {
    s.and_then(|x| x.trim().parse().ok()).unwrap_or(0)
}
pub(crate) fn parse_status_letter(x: u8) -> FileStatus {
    match x as char {
        'A' => FileStatus::Added,
        'M' => FileStatus::Modified,
        'D' => FileStatus::Deleted,
        'R' => FileStatus::Renamed,
        'C' => FileStatus::Copied,
        'T' => FileStatus::TypeChange,
        'U' => FileStatus::Conflicted,
        '?' => FileStatus::Untracked,
        _ => FileStatus::Unknown,
    }
}
