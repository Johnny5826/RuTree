//! Dialog drafts are separate from live preferences. Only a successful submit
//! applies settings. The same four input entities are reused for all dialogs.
use crate::{
    app::AppView,
    model::*,
    ops::Operation as Op,
    repository::{detect, Open},
};
use gpui::{Context, Window};
use rt_core::{
    detect_local_ssh, ssh_host_from_url, RepoSnapshot, ResetMode, SshClientKind, SshConfig, TabKind,
};
use std::path::PathBuf;

pub fn targets(repo: &RepoSnapshot) -> Vec<(String, String)> {
    repo.branches
        .iter()
        .filter(|b| !b.is_current)
        .map(|b| {
            let kind = if b.is_remote { "远程" } else { "本地" };
            (
                b.full_ref.clone(),
                format!("{kind}    {}", b.display_name()),
            )
        })
        .chain(
            repo.tags
                .iter()
                .map(|t| (t.full_ref.clone(), format!("标签    {}", t.name))),
        )
        .collect()
}
pub fn validate_url(value: &str) -> Result<(), String> {
    required(value, "地址或本地路径")?;
    if value.ends_with("://") || value.contains("://") && value.chars().any(char::is_whitespace) {
        return Err("请检查远程地址的格式".into());
    }
    Ok(())
}
pub fn form_slots(kind: Dialog, section: usize) -> &'static [usize] {
    use Dialog::*;
    match kind {
        Add | Stash | Rename | Push | Pull => &[0],
        Clone | Init | Branch | AddRemote => &[0, 1],
        EditRemote => &[1],
        Tag => &[0, 1, 2],
        Settings if section == 0 => &[0],
        Settings if section == 2 => &[1, 2, 3],
        Settings if section == 3 => &[4, 5, 6, 7, 8],
        _ => &[],
    }
}
impl AppView {
    pub fn form_fields(&self) -> Vec<Field> {
        let Some(kind) = self.m.form.kind else {
            return Vec::new();
        };
        let section = self.m.form.section;
        let slots = form_slots(kind, section);
        let open = self.m.form.ssh.client == SshClientKind::OpenSsh;
        slots
            .iter()
            .copied()
            .filter(|i| {
                if kind == Dialog::Settings && section == 3 {
                    if open {
                        *i <= 6
                    } else {
                        *i >= 7
                    }
                } else {
                    true
                }
            })
            .map(Field::Form)
            .collect()
    }
    pub fn ssh_draft(&self, cx: &gpui::App) -> SshConfig {
        let mut ssh = self.m.form.ssh.clone();
        let read = |i: usize| optional(&self.value(Field::Form(i), cx)).map(PathBuf::from);
        ssh.openssh_path = read(4);
        ssh.private_key = read(5);
        ssh.config_file = read(6);
        ssh.plink_path = read(7);
        ssh.ppk_key = read(8);
        ssh
    }
    pub fn cycle_form(
        &self,
        current: Option<Field>,
        reverse: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = self.form_fields();
        if keys.is_empty() {
            return;
        }
        let index = keys
            .iter()
            .position(|&k| Some(k) == current)
            .map_or(0, |i| {
                (i + if reverse { keys.len() - 1 } else { 1 }) % keys.len()
            });
        self.focus_field(Some(keys[index]), w, cx)
    }
    pub fn close_form(&mut self) {
        self.m.form = Form::default();
        self.next_focus = Some(None);
        self.m.menu = None
    }
    pub fn show(&mut self, kind: Dialog, cx: &mut Context<Self>) {
        use Dialog::*;
        self.m.menu = None;
        self.drag = None;
        let mut form = Form {
            kind: Some(kind),
            prefs: self.m.config.ui.clone(),
            ssh: self.m.config.ssh.clone(),
            ..Default::default()
        };
        let mut values: [String; 9] = Default::default();
        let mut hints = [""; 9];
        let repo = self.m.repo.as_ref();
        let head = if matches!(self.m.tab(), TabKind::History | TabKind::Search) {
            self.m.commit().map(|c| c.short_id.clone())
        } else {
            None
        };
        let at = head.unwrap_or_else(|| "HEAD".to_owned());
        match kind {
            Add => hints[0] = "本地仓库路径",
            Clone => {
                hints[0] = "https://… 或本地路径";
                hints[1] = "目标目录"
            }
            Init => {
                hints[0] = "仓库名称";
                values[1] = self.m.default_dir().to_string_lossy().into_owned()
            }
            Branch => {
                hints[0] = "例如 feature/sidebar";
                values[1] = at;
                form.checks[0] = true
            }
            Merge | Rebase => {
                if let Some(r) = repo {
                    let options = targets(r);
                    let selected = self.m.selected.branch.as_str();
                    // Only prefill a target the user explicitly selected; never
                    // fall back to the first branch alphabetically.
                    form.target = options
                        .iter()
                        .find(|(id, _)| id == selected)
                        .map(|p| p.0.clone())
                        .unwrap_or_default()
                }
            }
            Stash => hints[0] = "留空使用 Git 默认 WIP 说明",
            Tag => {
                hints[0] = "例如 v1.0.0";
                hints[1] = "留空创建轻量标签";
                values[2] = at
            }
            Push | Pull | Fetch => {
                if let Some(r) = repo {
                    form.target = if self.m.tab() == TabKind::Remotes {
                        self.m.remote().map(|s| s.name.clone())
                    } else {
                        None
                    }
                    .or_else(|| r.info.default_remote.clone())
                    .unwrap_or_default();
                    values[0] = r.info.current_branch.clone().unwrap_or_default();
                }
                hints[0] = "分支名称"
            }
            Reset => {
                form.target = self.m.commit().map(|c| c.id.clone()).unwrap_or_default();
                form.mode = Some(ResetMode::Mixed)
            }
            Settings => {
                let cfg = &self.m.config;
                // Echo what is actually present on this machine: when no
                // explicit SSH path was saved, pre-fill the detected ssh.exe,
                // ~/.ssh private key, config file, plink.exe and .ppk files.
                let local = detect_local_ssh(Some(self.m.git.program()));
                let pick = |saved: &Option<PathBuf>, detected: Option<&PathBuf>| {
                    saved
                        .as_ref()
                        .filter(|p| !p.as_os_str().is_empty())
                        .or(detected)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default()
                };
                values[0] = cfg
                    .clone_dir
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                values[1] = cfg.git_path.clone().unwrap_or_default();
                values[2] = cfg.user_name.clone().unwrap_or_default();
                values[3] = cfg.user_email.clone().unwrap_or_default();
                values[4] = pick(&cfg.ssh.openssh_path, local.openssh.as_ref());
                values[5] = pick(&cfg.ssh.private_key, local.keys.first());
                values[6] = pick(&cfg.ssh.config_file, local.config_file.as_ref());
                values[7] = pick(&cfg.ssh.plink_path, local.plink.as_ref());
                values[8] = pick(&cfg.ssh.ppk_key, local.ppk_keys.first());
                form.local_ssh = local;
                hints = [
                    "留空使用用户主目录",
                    "留空自动检测 Git",
                    "用户名称",
                    "电子邮箱",
                    "留空自动检测 ssh.exe",
                    "可选：~/.ssh/id_ed25519 等私钥",
                    "可选：自定义 ssh_config（默认 ~/.ssh/config）",
                    "留空自动检测 plink.exe",
                    "可选：PuTTY 私钥 .ppk",
                ]
            }
            AddRemote | EditRemote => {
                hints[0] = "例如 origin";
                hints[1] = "HTTPS、SSH 或本地路径";
                if kind == EditRemote {
                    if let Some(r) = self.m.remote() {
                        values[0] = r.name.clone();
                        values[1] = r.fetch_url.clone()
                    }
                }
            }
            Rename => {
                form.target = self.m.selected.branch.clone();
                values[0] = self.m.branch().map(|b| b.name.clone()).unwrap_or_default()
            }
            Confirm | Shortcuts | About => {}
        }
        for (i, (value, hint)) in values.into_iter().zip(hints).enumerate() {
            self.field(Field::Form(i)).update(cx, |input, cx| {
                input.set_value(value, cx);
                input.placeholder(hint, cx)
            })
        }
        self.m.form = form;
        self.next_focus = Some(self.form_fields().first().copied());
        cx.notify()
    }
    pub fn browse(&mut self, index: usize, exe: bool, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        let path = PathBuf::from(self.value(Field::Form(index), cx));
        let mut dialog = rfd::FileDialog::new();
        if path.is_dir() {
            dialog = dialog.set_directory(&path)
        }
        let result = if exe {
            dialog.add_filter("可执行文件", &["exe"]).pick_file()
        } else {
            dialog.pick_folder()
        };
        if let Some(path) = result {
            self.set(Field::Form(index), path.to_string_lossy(), cx);
            if self.m.form.kind == Some(Dialog::Clone) {
                self.m.form.manual_dest = true
            }
            self.m.form.error.clear()
        }
        self.next_focus = Some(Some(Field::Form(index)));
        cx.notify()
    }
    pub fn browse_file(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        let path = PathBuf::from(self.value(Field::Form(index), cx));
        let mut dialog = rfd::FileDialog::new();
        if path.is_file() {
            if let Some(parent) = path.parent() {
                dialog = dialog.set_directory(parent);
            }
        }
        if let Some(path) = dialog.pick_file() {
            self.set(Field::Form(index), path.to_string_lossy(), cx);
            self.m.form.error.clear();
        }
        self.next_focus = Some(Some(Field::Form(index)));
        cx.notify()
    }
    pub fn ssh_test_host(&self) -> String {
        if let Some(repo) = &self.m.repo {
            let preferred = repo.info.default_remote.as_deref();
            let ordered = repo
                .remotes
                .iter()
                .filter(|r| Some(r.name.as_str()) == preferred)
                .chain(repo.remotes.iter());
            for remote in ordered {
                if let Some(host) = ssh_host_from_url(&remote.fetch_url)
                    .or_else(|| ssh_host_from_url(&remote.push_url))
                {
                    return host;
                }
            }
        }
        "github.com".to_owned()
    }
    pub fn test_ssh(&mut self, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        let ssh = self.ssh_draft(cx);
        let git_program = self.m.git.program().to_path_buf();
        let host = self.ssh_test_host();
        self.m.form.error.clear();
        self.m.form.info.clear();
        self.m.busy = Some("正在验证 SSH 认证…");
        self.next_focus = Some(None);
        self.background(
            cx,
            move || -> Result<(String, String), String> {
                let version = ssh.test(Some(&git_program)).map_err(|e| e.to_string())?;
                // Verify real authentication (key/config/agent), not just -V.
                let auth = ssh
                    .test_auth(&host, Some(&git_program))
                    .map_err(|e| e.to_string())?;
                Ok((version, auth))
            },
            move |v, res, _cx| {
                v.m.busy = None;
                if v.m.form.kind != Some(Dialog::Settings) {
                    return;
                }
                match res {
                    Ok((version, auth)) => {
                        let version = version.split(" — ").next().unwrap_or(&version);
                        v.m.form.error.clear();
                        v.m.form.info = format!("SSH 认证成功 · {auth} · {version}");
                    }
                    Err(e) => {
                        v.m.form.info.clear();
                        v.m.form.error = short_error(&format!("SSH 认证失败，{e}"));
                    }
                }
            },
        )
    }
    pub fn test_git(&mut self, save: bool, cx: &mut Context<Self>) {
        let git_path = optional(&self.value(Field::Form(1), cx));
        let clone_dir = optional(&self.value(Field::Form(0), cx)).map(PathBuf::from);
        let name = optional(&self.value(Field::Form(2), cx));
        let email = optional(&self.value(Field::Form(3), cx));
        let ssh = self.ssh_draft(cx);
        self.m.form.error.clear();
        self.m.form.info.clear();
        self.m.busy = Some(if save {
            "正在保存设置…"
        } else {
            "正在测试 Git…"
        });
        self.next_focus = Some(None);
        self.background(
            cx,
            move || {
                let outcome = detect(git_path.clone()).map(|(mut git, version)| {
                    // Validate the SSH draft and prepare the Git handle with the
                    // new GIT_SSH_COMMAND; only commit it if the test succeeds.
                    let ssh_check = ssh.test(Some(git.program()));
                    if ssh_check.is_ok() {
                        let _ = git.apply_ssh(&ssh);
                    }
                    (git, version, ssh_check)
                });
                (outcome, git_path, ssh)
            },
            move |v, (res, git_path, ssh), cx| {
                // Always clear the busy flag, even if the settings dialog was
                // closed or replaced while the Git check was in flight.
                v.m.busy = None;
                if v.m.form.kind != Some(Dialog::Settings) {
                    return;
                }
                match res {
                    Err(e) => {
                        v.m.form.error = short_error(&format!("Git 检测失败，{e}"));
                        v.m.form.section = 2;
                        v.next_focus = Some(Some(Field::Form(1)))
                    }
                    Ok((git, version, ssh_check)) if save => {
                        if let Err(e) = ssh_check {
                            v.m.form.error = short_error(&format!("SSH 配置无效，{e}"));
                            v.m.form.section = 3;
                            v.next_focus = Some(v.form_fields().first().copied());
                            return;
                        }
                        let c = &mut v.m.config;
                        let p = &v.m.form.prefs;
                        c.ui.theme = p.theme;
                        c.ui.diff_wrap = p.diff_wrap;
                        c.ui.show_graph = p.show_graph;
                        c.ui.confirm_discard = p.confirm_discard;
                        c.ui.log_scope = p.log_scope;
                        c.clone_dir = clone_dir;
                        c.git_path = git_path;
                        c.user_name = name;
                        c.user_email = email;
                        c.ssh = ssh;
                        v.m.git = git;
                        v.m.version = version;
                        v.m.scope = p.log_scope;
                        v.m.ssh_error.clear();
                        v.close_form();
                        v.changed(cx);
                        v.toast("设置已保存", false, cx);
                        v.refresh(false, cx)
                    }
                    Ok((git, version, ssh_check)) => {
                        let ssh_text = match ssh_check {
                            Ok(_) => "SSH 就绪".to_owned(),
                            Err(e) => format!("SSH 未就绪：{e}"),
                        };
                        v.m.form.info = format!(
                            "Git {version}  ·  {}  ·  {ssh_text}",
                            git.program().display()
                        )
                    }
                }
            },
        )
    }
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        self.m.form.dropdown = false;
        if let Err(e) = self.validated_submit(cx) {
            self.m.form.error = e;
            cx.notify()
        }
    }
    fn validated_submit(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        use Dialog::*;
        let Some(kind) = self.m.form.kind else {
            return Ok(());
        };
        let [a, b, c] = [0, 1, 2].map(|i| self.value(Field::Form(i), cx).trim().to_owned());
        let checks = self.m.form.checks;
        let target = self.m.form.target.clone();
        let op = match kind {
            Add => {
                required(&a, "仓库路径")?;
                self.open(Open::Existing(a.into()), cx);
                return Ok(());
            }
            Clone => {
                validate_url(&a)?;
                required(&b, "目标目录")?;
                // A URL such as `C:\` has no repository name; never let the
                // auto-suggested destination collapse to the clone directory itself.
                let default = self.m.default_dir();
                let norm = |s: &str| {
                    s.trim()
                        .trim_end_matches(['/', '\\'])
                        .replace('\\', "/")
                        .to_lowercase()
                };
                if norm(&b) == norm(&default.to_string_lossy()) {
                    return Err("目标目录不能是默认克隆目录本身，请在其下指定新的仓库文件夹".into());
                }
                self.open(Open::Clone(a, b.into(), checks[0]), cx);
                return Ok(());
            }
            Init => {
                validate_repo_name(&a)?;
                required(&b, "父目录")?;
                self.open(Open::Init(b.into(), a), cx);
                return Ok(());
            }
            Branch => {
                validate_ref(&a)?;
                if !b.is_empty() {
                    required(&b, "起始点")?
                }
                let start = if b == "HEAD" { None } else { optional(&b) };
                Op::Branch(a, start, checks[0])
            }
            Merge | Rebase => {
                required(&target, "目标分支或标签")?;
                if kind == Merge {
                    Op::Merge(target, checks[0])
                } else {
                    Op::Rebase(target)
                }
            }
            Stash => Op::Stash(a, checks[0]),
            Tag => {
                validate_ref(&a)?;
                if !c.is_empty() {
                    required(&c, "目标提交")?
                }
                Op::Tag(a, optional(&b), optional(&c))
            }
            Push | Pull => {
                required(&target, "远程仓库")?;
                validate_ref(&a)?;
                if kind == Push {
                    Op::Push(target, a, checks)
                } else {
                    Op::Pull(target, a, checks[0])
                }
            }
            Fetch => Op::Fetch(optional(&target), checks[0]),
            Reset => {
                required(&target, "目标提交")?;
                let mode = self.m.form.mode.unwrap_or(ResetMode::Mixed);
                if mode == ResetMode::Hard {
                    // Hard reset permanently discards tracked worktree changes, so
                    // it always goes through an explicit confirmation step (even
                    // when submitted by pressing Enter).
                    let short: String = target.chars().take(7).collect();
                    self.confirm(
                        "确认硬重置？",
                        format!(
                            "将把当前分支重置到 {short}，并永久丢弃所有已跟踪的未提交更改（--hard）。此操作无法撤销。"
                        ),
                        "硬重置",
                        Op::Reset(target, ResetMode::Hard),
                        cx,
                    );
                    return Ok(());
                }
                Op::Reset(target, mode)
            }
            Settings => {
                self.test_git(true, cx);
                return Ok(());
            }
            About | Shortcuts => {
                self.close_form();
                return Ok(());
            }
            Confirm => self
                .m
                .form
                .confirm
                .as_ref()
                .ok_or("确认目标已失效")?
                .action
                .clone(),
            AddRemote | EditRemote => {
                validate_ref(&a)?;
                validate_url(&b)?;
                Op::Remote(a, b, kind == EditRemote)
            }
            Rename => {
                validate_ref(&a)?;
                let old = ref_title(&target);
                if a == old {
                    return Err("请输入不同的新名称".into());
                }
                Op::Rename(old.to_owned(), a)
            }
        };
        self.perform(op, cx);
        Ok(())
    }
}
