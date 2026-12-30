use crate::{app::AppView, model::*, ops::Operation as Op, repository::Open};
use gpui::{ClipboardItem, Context, Window};
use rt_core::{FileStatus, RepoState, TabKind, UiPrefs};
use std::{path::Path, process::Command as Process};

pub fn launch(path: &Path, terminal: bool) -> std::io::Result<()> {
    let mut cmd = if terminal {
        #[cfg(windows)]
        let mut cmd = {
            use std::os::windows::process::CommandExt;
            let mut p = Process::new("cmd.exe");
            p.arg("/D").creation_flags(0x00000010);
            p
        };
        #[cfg(target_os = "macos")]
        let mut cmd = {
            let mut p = Process::new("open");
            p.args(["-a", "Terminal"]).arg(path);
            p
        };
        #[cfg(all(not(windows), not(target_os = "macos")))]
        let mut cmd = Process::new("x-terminal-emulator");
        cmd.current_dir(path);
        cmd
    } else {
        let mut cmd = Process::new(if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        });
        cmd.arg(path);
        cmd
    };
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
impl AppView {
    pub fn enabled(&self, cmd: Command) -> bool {
        use Command::*;
        let m = &self.m;
        if m.busy.is_some() {
            return false;
        }
        if m.form.kind.is_some() {
            // Merge/Rebase must have an explicitly chosen target: never let an
            // accidental Enter merge or rebase onto an arbitrary prefilled branch.
            if matches!(cmd, Submit)
                && matches!(m.form.kind, Some(Dialog::Merge | Dialog::Rebase))
                && m.form.target.is_empty()
            {
                return false;
            }
            return matches!(cmd, Submit | Close);
        }
        let Some(repo) = &m.repo else {
            return matches!(
                cmd,
                Show(
                    Dialog::Settings
                        | Dialog::About
                        | Dialog::Shortcuts
                        | Dialog::Init
                        | Dialog::Add
                        | Dialog::Clone
                ) | Quit
                    | Sidebar
                    | Graph
                    | Wrap
                    | Theme(_)
                    | Layout
                    | OpenBookmark
                    | RevealBookmark
                    | Forget
            );
        };
        match cmd {
            CopyId | Pick | Show(Dialog::Reset) => m.commit().is_some(),
            CopyPath => {
                matches!(
                    m.tab(),
                    TabKind::History | TabKind::Search | TabKind::FileStatus
                ) && m.preview().file.is_some()
            }
            Checkout => m.branch().is_some_and(|b| !b.is_current),
            DeleteBranch => m.branch().is_some_and(|b| !b.is_current && !b.is_remote),
            Show(Dialog::Rename) => m.branch().is_some_and(|b| !b.is_remote),
            Show(Dialog::Merge | Dialog::Rebase) if m.tab() == TabKind::Branches => {
                m.branch().is_some_and(|b| !b.is_current)
            }
            CopyBranch => m.branch().is_some(),
            DeleteTag | TagHistory | Detach => m.tag().is_some(),
            RemoveRemote | Show(Dialog::EditRemote) => m.remote().is_some(),
            Apply | Pop | DropStash => m.stash().is_some(),
            Abort(state) => state == m.state() && state != RepoState::Normal,
            Continue => m.state() != RepoState::Normal && repo.status.conflicts.is_empty(),
            Stage => m.working.file.is_some(),
            Discard => m
                .working
                .file
                .as_ref()
                .is_some_and(|f| !f.staged && f.status != FileStatus::Conflicted),
            DiscardAll => !repo.status.unstaged.is_empty(),
            Commit => {
                m.tab() == TabKind::FileStatus
                    && repo.status.conflicts.is_empty()
                    && !repo.info.is_bare
                    && (!repo.status.staged.is_empty() || m.amend || m.stage_all)
            }
            _ => true,
        }
    }
    pub fn switch(&mut self, tab: TabKind, cx: &mut Context<Self>) {
        if self.m.repo.is_none() {
            return;
        }
        self.m.config.ui.active_tab = tab;
        self.m.menu = None;
        self.next_focus = if tab == TabKind::FileStatus {
            Some(Some(Field::Title))
        } else {
            Some(None)
        };
        if tab == TabKind::Search && self.m.search.is_none() && !self.m.search_pending {
            self.search(cx)
        }
        self.changed(cx);
        cx.notify()
    }
    pub fn revision(&mut self, rev: Option<String>, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        if rev.is_some() {
            self.m.history_all = false;
        }
        self.branch_menu_open = false;
        self.set(Field::Filter, "", cx);
        let Some(path) = self.m.path().map(std::path::PathBuf::from) else {
            return;
        };
        self.switch(TabKind::History, cx);
        let git = self.m.git.clone();
        let scope = if self.m.history_all {
            rt_core::LogScope::All
        } else {
            rt_core::LogScope::Current
        };
        let request = self.m.ticket();
        self.m.revision_request = request;
        self.m.revision_pending = true;
        self.background(
            cx,
            move || {
                let result = match &rev {
                    Some(name) => git.history_for(&path, name, LIMIT),
                    None => git.history(&path, scope, LIMIT),
                };
                (rev, result)
            },
            move |v, (rev, res), cx| {
                if request != v.m.revision_request {
                    return;
                }
                v.m.revision_pending = false;
                match res {
                    Ok(log) => {
                        if let Some(repo) = &mut v.m.repo {
                            repo.history = log
                        }
                        v.m.revision = rev;
                        v.m.history = Panel::default();
                        v.sync_filtered(cx)
                    }
                    Err(e) => v.toast(e.to_string(), true, cx),
                }
            },
        )
    }
    /// History selector: show all branches (older behavior as an explicit choice).
    pub fn select_history_all(&mut self, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        self.m.history_all = true;
        self.m.revision = None;
        self.branch_menu_open = false;
        self.revision(None, cx);
    }

    /// History selector: current branch (`rev = None`) or a specific ref.
    pub fn select_history_branch(&mut self, rev: Option<String>, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        self.m.history_all = false;
        self.m.revision = None;
        if let Some(r) = &rev {
            self.m.selected.branch = r.clone();
        }
        self.branch_menu_open = false;
        self.revision(rev, cx);
    }

    pub fn checkout(&mut self, name: String, remote: bool, cx: &mut Context<Self>) {
        self.perform(Op::Checkout(name, remote), cx)
    }
    pub fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.toast("已复制到剪贴板", false, cx)
        }
    }
    pub fn dispatch(&mut self, cmd: Command, w: &mut Window, cx: &mut Context<Self>) {
        use Command::*;
        if !self.enabled(cmd) {
            return;
        }
        let menu = self.m.menu.take();
        let bookmark = menu.and_then(|(kind, _, _)| {
            if let Menu::Bookmark(i) = kind {
                self.m.config.bookmarks.get(i).cloned()
            } else {
                None
            }
        });
        match cmd {
            Show(kind) => self.show(kind, cx),
            Close => self.close_form(),
            Submit => self.submit(cx),
            Tab(tab) => self.switch(tab, cx),
            Refresh => {
                self.m.failure.clear();
                self.refresh(false, cx)
            }
            Quit => {
                self.bounds(w);
                if let Err(e) = self.m.save() {
                    self.toast(e.to_string(), true, cx)
                } else {
                    cx.quit()
                }
            }
            Terminal | Explorer | RevealBookmark => {
                if let Some(path) = bookmark
                    .as_ref()
                    .map(|b| b.path.as_path())
                    .or_else(|| self.m.path())
                {
                    if let Err(e) = launch(path, cmd == Terminal) {
                        self.toast(format!("打开失败 {e}"), true, cx)
                    }
                }
            }
            OpenBookmark => {
                if let Some(b) = bookmark {
                    self.open(Open::Existing(b.path), cx)
                }
            }
            Forget => {
                if let Some(b) = bookmark {
                    let selected = self.m.config.selected_repo.as_ref() == Some(&b.path);
                    self.m.git.remove_bookmark(&mut self.m.config, &b.id);
                    if selected {
                        self.clear_repo(cx)
                    }
                    self.changed(cx);
                    self.toast("已从书签移除，磁盘文件保留", false, cx)
                }
            }
            Sidebar | Graph | Wrap | Theme(_) | Layout => {
                let ui = &mut self.m.config.ui;
                match cmd {
                    Sidebar => ui.show_sidebar = !ui.show_sidebar,
                    Graph => ui.show_graph = !ui.show_graph,
                    Wrap => ui.diff_wrap = !ui.diff_wrap,
                    Theme(t) => ui.theme = t,
                    _ => {
                        let defaults = UiPrefs::default();
                        ui.show_sidebar = true;
                        ui.sidebar_width = defaults.sidebar_width;
                        ui.details_width = defaults.details_width;
                        ui.history_split = defaults.history_split;
                        ui.show_graph = true;
                    }
                }
                self.changed(cx)
            }
            CopyId => {
                if let Some(c) = self.m.commit() {
                    self.copy(c.id.clone(), cx)
                }
            }
            CopyPath => {
                if let Some(f) = &self.m.preview().file {
                    self.copy(f.path.clone(), cx)
                }
            }
            CopyBranch => {
                if let Some(b) = self.m.branch() {
                    self.copy(b.display_name(), cx)
                }
            }
            Checkout => {
                if let Some(b) = self.m.branch() {
                    self.checkout(b.display_name(), b.is_remote, cx)
                }
            }
            DeleteBranch => {
                if let Some(b) = self.m.branch() {
                    self.perform(Op::DeleteBranch(b.name.clone(), false), cx)
                }
            }
            DeleteTag => {
                if let Some(tag) = self.m.tag() {
                    self.confirm(
                        "删除标签？",
                        format!("确定删除本地标签 {}？", tag.name),
                        "删除",
                        Op::DeleteTag(tag.name.clone()),
                        cx,
                    )
                }
            }
            Detach => {
                if let Some(tag) = self.m.tag() {
                    self.perform(Op::Detach(tag.target_id.clone()), cx)
                }
            }
            TagHistory => {
                if let Some(t) = self.m.tag() {
                    self.revision(Some(t.full_ref.clone()), cx)
                }
            }
            RemoveRemote => {
                if let Some(r) = self.m.remote() {
                    self.confirm(
                        "移除远程？",
                        format!("将从仓库配置中移除 {} 及对应的远程跟踪分支。", r.name),
                        "移除",
                        Op::RemoveRemote(r.name.clone()),
                        cx,
                    )
                }
            }
            Apply | Pop | DropStash => {
                if let Some(s) = self.m.stash() {
                    match cmd {
                        Apply => self.perform(Op::Apply(s.index), cx),
                        Pop => self.perform(Op::Pop(s.index), cx),
                        _ => self.confirm(
                            "删除储藏？",
                            format!("确定删除 {}？\n{}", s.selector, s.message),
                            "删除",
                            Op::Drop(s.index),
                            cx,
                        ),
                    }
                }
            }
            Pick => {
                if let Some(c) = self.m.commit() {
                    self.perform(Op::Pick(c.id.clone()), cx)
                }
            }
            Abort(state) => self.confirm(
                "中止当前操作？",
                format!("{}。确定中止并还原操作前的状态？", state_label(state)),
                "中止",
                Op::Abort(state),
                cx,
            ),
            Continue => {
                if self.m.state() == RepoState::Merging {
                    self.switch(TabKind::FileStatus, cx);
                    if self.value(Field::Title, cx).trim().is_empty() {
                        self.set(Field::Title, "完成合并", cx)
                    }
                    self.next_focus = Some(Some(Field::Title));
                    self.toast("提交已解决的更改以完成合并", false, cx)
                } else {
                    self.perform(Op::Continue(self.m.state()), cx)
                }
            }
            Stage => {
                if let Some(f) = &self.m.working.file {
                    self.perform(Op::Stage(f.path.clone(), !f.staged), cx)
                }
            }
            Discard | DiscardAll => self.discard(cmd == DiscardAll, false, cx),
            Commit => {
                match join_message(&self.value(Field::Title, cx), &self.value(Field::Body, cx)) {
                    Ok(s) => self.perform(Op::Commit(s, self.m.amend, self.m.stage_all), cx),
                    Err(e) => {
                        self.toast(e, true, cx);
                        self.next_focus = Some(Some(Field::Title))
                    }
                }
            }
            Search => {
                self.m.config.ui.active_tab = TabKind::Search;
                self.changed(cx);
                self.search(cx);
                self.next_focus = Some(Some(Field::Search))
            }
        }
        cx.notify()
    }
}
