use crate::{app::AppView, cli::Page, diff_view::DiffData, model::*};
use gpui::{Context, ScrollStrategy};
use rt_core::*;
use std::{path::PathBuf, rc::Rc};

pub enum Open {
    Existing(PathBuf),
    Clone(String, PathBuf, bool),
    Init(PathBuf, String),
    Demo(PathBuf),
}
pub fn detect(path: Option<String>) -> GitResult<(Git, String)> {
    let git = match path {
        Some(p) => Git::with_program(p),
        None => Git::discover()?,
    };
    let version = git.version()?.trim_start_matches("git version ").to_owned();
    Ok((git, version))
}
fn open_repo(
    git: &Git,
    mut config: AppConfig,
    source: Open,
) -> Result<(RepoSnapshot, Vec<Bookmark>, Bookmark), String> {
    let path = match source {
        Open::Existing(p) => {
            git.validate_repository(&p)
                .map_err(|e| format!("不是有效的 Git 仓库\n{e}"))?
                .path
        }
        Open::Init(parent, name) => {
            let p = git.init_repo(&parent, &name).map_err(|e| e.to_string())?;
            // Apply RuTree's configured default identity to the brand-new
            // repository only; existing repositories keep their own identity.
            if config.user_name.is_some() || config.user_email.is_some() {
                git.configure_identity(
                    &p,
                    config.user_name.as_deref(),
                    config.user_email.as_deref(),
                )
                .map_err(|e| e.to_string())?;
            }
            p
        }
        Open::Clone(url, path, recursive) => git
            .clone_repo(&url, &path, recursive)
            .map_err(|e| e.to_string())?,
        Open::Demo(path) => git.create_demo_repo(&path).map_err(|e| e.to_string())?,
    };
    let bookmark = git
        .add_bookmark(&mut config, &path, None)
        .map_err(|e| e.to_string())?;
    let snapshot = git
        .snapshot(&path, LogScope::Current, LIMIT)
        .map_err(|e| e.to_string())?;
    Ok((snapshot, config.bookmarks, bookmark))
}
impl AppView {
    pub fn startup(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.m.start.take() else {
            return;
        };
        let custom = self.m.config.git_path.clone();
        let ssh_cfg = self.m.config.ssh.clone();
        self.m.busy = Some("正在检测 Git…");
        self.background(
            cx,
            move || {
                detect(custom).map(|(mut git, version)| {
                    // Network operations use GIT_SSH_COMMAND built from the saved
                    // SSH preferences; a broken config never blocks startup, it
                    // is surfaced in Settings → SSH instead.
                    let ssh_err = git.apply_ssh(&ssh_cfg).err().map(|e| e.to_string());
                    (git, version, ssh_err)
                })
            },
            move |v, res, cx| {
                v.m.busy = None;
                match res {
                    Err(e) => {
                        v.m.version = "不可用".into();
                        v.toast(format!("Git 不可用，请在设置中检查路径。{e}"), true, cx);
                        return;
                    }
                    Ok((git, version, ssh_err)) => {
                        v.m.git = git;
                        v.m.version = version;
                        v.m.ssh_error = ssh_err.unwrap_or_default();
                    }
                }
                if args.demo {
                    if let Some(dir) = args.dir {
                        v.open(Open::Demo(dir.join("RuTree-Demo")), cx)
                    }
                } else if let Some(path) = args
                    .repo
                    .or_else(|| v.m.config.selected_repo.clone())
                    .or_else(|| v.m.config.bookmarks.first().map(|b| b.path.clone()))
                {
                    v.open(Open::Existing(path), cx);
                }
            },
        )
    }
    pub fn open(&mut self, source: Open, cx: &mut Context<Self>) {
        if self.m.busy.is_some() {
            return;
        }
        let message = match &source {
            Open::Clone(..) => "正在克隆仓库…",
            Open::Init(..) => "正在创建仓库…",
            Open::Demo(_) => "正在构建演示仓库…",
            Open::Existing(_) => "正在打开仓库…",
        };
        let demo = matches!(source, Open::Demo(_));
        self.m.busy = Some(message);
        self.m.menu = None;
        self.m.form.error.clear();
        let (git, config) = (self.m.git.clone(), self.m.config.clone());
        self.background(
            cx,
            move || open_repo(&git, config, source),
            move |v, res, cx| {
                v.m.busy = None;
                match res {
                    Ok((repo, bookmarks, bookmark)) => {
                        let page = v.m.demo_page.take();
                        let first = v.m.repo.is_none();
                        let switched = v.m.path() != Some(repo.info.path.as_path());
                        if switched {
                            v.clear_repo(cx);
                            if !first {
                                v.m.config.ui.active_tab = TabKind::History
                            }
                        }
                        v.m.config.bookmarks = bookmarks;
                        v.close_form();
                        if !switched {
                            // Reopening the current repository loads the default
                            // snapshot; drop any previous revision filter so the
                            // chip/sidebar highlight cannot disagree with the list.
                            v.m.revision = None;
                        }
                        if page != Some(Page::Welcome) {
                            v.m.config.selected_repo = Some(bookmark.path);
                            v.accept(repo, switched, cx);
                            if let Some(Page::Modal(kind)) = page {
                                if kind == Dialog::Confirm {
                                    if let Some(file) =
                                        v.m.repo
                                            .as_ref()
                                            .and_then(|r| r.status.unstaged.first())
                                            .cloned()
                                    {
                                        v.load_diff(file, TabKind::FileStatus, cx);
                                        v.discard(false, true, cx)
                                    }
                                } else {
                                    v.show(kind, cx)
                                }
                            } else if !demo {
                                v.toast(format!("已打开 {}", bookmark.name), false, cx)
                            }
                        }
                        v.changed(cx)
                    }
                    Err(e) => {
                        if v.m.repo.is_none() {
                            v.m.config.selected_repo = None;
                            v.changed(cx)
                        }
                        v.m.demo_page = None;
                        v.m.form.error = short_error(&e);
                        v.toast(e, true, cx);
                    }
                }
            },
        );
        cx.notify()
    }
    pub fn clear_repo(&mut self, cx: &mut Context<Self>) {
        self.m.generation = self.m.ticket();
        self.m.repo = None;
        self.m.selected = Selection::default();
        self.m.revision = None;
        self.m.history_all = false;
        self.branch_menu_open = false;
        self.m.working = Preview::default();
        self.m.history = Panel::default();
        self.m.results = Panel::default();
        self.m.config.selected_repo = None;
        self.m.details.clear();
        self.m.search = None;
        self.m.search_pending = false;
        self.m.revision_pending = false;
        self.m.query.clear();
        self.m.amend = false;
        self.m.stage_all = false;
        self.m.push_after_commit = false;
        self.m.failure.clear();
        self.work_options_open = false;
        self.m.scope = self.m.config.ui.log_scope;
        for key in [
            Field::Quick,
            Field::Tree,
            Field::Filter,
            Field::Search,
            Field::Branches,
            Field::Tags,
            Field::Remotes,
            Field::Stashes,
            Field::Title,
            Field::Body,
            Field::WorkSearch,
        ] {
            self.set(key, "", cx)
        }
        self.next_focus = Some(None);
    }
    pub fn refresh(&mut self, head: bool, cx: &mut Context<Self>) {
        let Some(path) = self.m.path().map(PathBuf::from) else {
            return;
        };
        if self.m.busy.is_some() {
            return;
        }
        let git = self.m.git.clone();
        let scope = if self.m.history_all {
            LogScope::All
        } else {
            LogScope::Current
        };
        if head {
            self.m.revision = None;
            self.set(Field::Filter, "", cx)
        }
        let rev = self.m.revision.clone();
        self.m.busy = Some("正在刷新仓库…");
        self.background(
            cx,
            move || {
                let mut repo = git.snapshot(&path, scope, LIMIT)?;
                let mut invalid = false;
                if let Some(rev) = rev {
                    if repo.branches.iter().any(|b| b.full_ref == rev)
                        || repo.tags.iter().any(|t| t.full_ref == rev)
                    {
                        repo.history = git.history_for(&path, &rev, LIMIT)?;
                    } else {
                        invalid = true
                    }
                }
                Ok::<_, GitError>((repo, invalid))
            },
            move |v, res, cx| {
                v.m.busy = None;
                match res {
                    Ok((repo, invalid)) => {
                        if invalid {
                            v.m.revision = None
                        }
                        v.accept(repo, head, cx);
                    }
                    Err(e) => {
                        v.m.revision = None;
                        v.toast(format!("刷新失败 {e}"), true, cx)
                    }
                }
            },
        );
        cx.notify()
    }
    fn accept(&mut self, repo: RepoSnapshot, head: bool, cx: &mut Context<Self>) {
        self.m.generation = self.m.ticket();
        self.m.details.clear();
        self.m.selected.retain(&repo);
        self.m.revision_pending = false;
        self.m.search_pending = false;
        self.m.search = None;
        self.m.results.detail = None;
        let file = choose_file(work_files(&repo.status), self.m.working.file.as_ref());
        self.m.working = Preview::default();
        self.m.history.detail = None;
        if head {
            self.m.history.id = repo.info.head_full.clone();
            self.m.history.preview = Preview::default()
        }
        self.m.repo = Some(repo);
        self.sync_filtered(cx);
        if let Some(file) = file {
            self.load_diff(file, TabKind::FileStatus, cx)
        }
        if self.m.tab() == TabKind::Search {
            self.search(cx)
        }
    }
    pub fn sync_filtered(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = &self.m.repo else { return };
        let rows = filtered(&repo.history, &self.value(Field::Filter, cx));
        let ix = rows
            .iter()
            .position(|&i| repo.history.commits[i].id == self.m.history.id)
            .unwrap_or_default();
        if let Some(&i) = rows.get(ix) {
            let id = repo.history.commits[i].id.clone();
            self.m
                .history
                .scroll
                .scroll_to_item(ix, ScrollStrategy::Nearest);
            if self.m.history.id != id || self.m.history.detail.is_none() {
                self.select_commit(id, false, cx)
            }
        } else {
            self.m.history = Panel::default()
        }
    }
    pub fn search(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.m.path().map(PathBuf::from) else {
            return;
        };
        let git = self.m.git.clone();
        let scope = self.m.scope;
        let query = self.value(Field::Search, cx);
        self.m.query = query.clone();
        let request = self.m.ticket();
        self.m.search_request = request;
        self.m.search_pending = true;
        self.m.search = None;
        self.background(
            cx,
            move || git.search_commits(&path, &query, scope, LIMIT),
            move |v, res, cx| {
                if v.m.search_request != request {
                    return;
                }
                v.m.search_pending = false;
                match res {
                    Ok(history) => {
                        let index = history
                            .commits
                            .iter()
                            .position(|c| c.id == v.m.results.id)
                            .unwrap_or_default();
                        let id = history.commits.get(index).map(|c| c.id.clone());
                        v.m.search = Some(history);
                        if let Some(id) = id {
                            v.m.results
                                .scroll
                                .scroll_to_item(index, ScrollStrategy::Nearest);
                            v.select_commit(id, true, cx)
                        } else {
                            v.m.results = Panel::default()
                        }
                    }
                    Err(e) => {
                        v.m.results = Panel::default();
                        v.toast(format!("搜索失败 {e}"), true, cx)
                    }
                }
            },
        );
        cx.notify()
    }
    pub fn select_commit(&mut self, id: String, search: bool, cx: &mut Context<Self>) {
        let Some(path) = self.m.path().map(PathBuf::from) else {
            return;
        };
        let request = self.m.ticket();
        let panel = self.m.panel_mut(search);
        panel.request = request;
        let prior = if panel.id == id {
            panel.preview.file.take()
        } else {
            None
        };
        panel.id = id.clone();
        panel.detail = None;
        panel.preview = Preview::default();
        self.info_scroll.set_offset(Default::default());
        self.files_scroll.set_offset(Default::default());
        if let Some(detail) = self.m.details.get(&id).cloned() {
            self.show_detail(detail, search, prior, cx)
        } else {
            let git = self.m.git.clone();
            self.background(
                cx,
                move || git.commit_detail(&path, &id),
                move |v, result, cx| {
                    if v.m.panel_mut(search).request != request {
                        return;
                    }
                    match result {
                        Ok(d) => {
                            let detail = Rc::new(d);
                            if v.m.details.len() >= 64 {
                                v.m.details.clear()
                            }
                            v.m.details.insert(detail.commit.id.clone(), detail.clone());
                            v.show_detail(detail, search, prior, cx)
                        }
                        Err(e) => {
                            v.m.panel_mut(search).detail = Some(Err(short_error(&e.to_string())));
                            v.toast(e.to_string(), true, cx)
                        }
                    }
                },
            )
        }
        cx.notify()
    }
    fn show_detail(
        &mut self,
        d: Rc<CommitDetail>,
        search: bool,
        prior: Option<FileChange>,
        cx: &mut Context<Self>,
    ) {
        let file = choose_file(d.files.iter(), prior.as_ref());
        self.m.panel_mut(search).detail = Some(Ok(d));
        if let Some(f) = file {
            self.load_diff(
                f,
                if search {
                    TabKind::Search
                } else {
                    TabKind::History
                },
                cx,
            )
        }
    }
    pub fn load_diff(&mut self, file: FileChange, tab: TabKind, cx: &mut Context<Self>) {
        let Some(path) = self.m.path().map(PathBuf::from) else {
            return;
        };
        let git = self.m.git.clone();
        let request = self.m.ticket();
        let working = tab == TabKind::FileStatus;
        let search = tab == TabKind::Search;
        let id = self.m.panel_mut(search).id.clone();
        let preview = if working {
            &mut self.m.working
        } else {
            &mut self.m.panel_mut(search).preview
        };
        *preview = Preview {
            file: Some(file.clone()),
            request,
            ..Default::default()
        };
        self.background(
            cx,
            move || {
                let diff = if working {
                    git.working_file_diff(&path, &file)
                } else {
                    git.commit_file_diff(&path, &id, &file.path)
                };
                diff.map(DiffData::new)
                    .map_err(|e| short_error(&e.to_string()))
            },
            move |v, res, _| {
                let target = if working {
                    &mut v.m.working
                } else {
                    &mut v.m.panel_mut(search).preview
                };
                if target.request == request {
                    target.wrapped = res.as_ref().ok().map(|d| {
                        gpui::ListState::new(d.rows.len(), gpui::ListAlignment::Top, gpui::px(150.))
                    });
                    target.result = Some(res)
                }
            },
        );
        cx.notify()
    }
    pub fn move_commit(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(log) = self.m.log() else { return };
        let search = self.m.tab() == TabKind::Search;
        let query = if search {
            String::new()
        } else {
            self.value(Field::Filter, cx)
        };
        let rows = filtered(log, &query);
        let ix = rows
            .iter()
            .position(|&i| log.commits[i].id == self.m.panel().id)
            .unwrap_or_default();
        let next = if down { ix + 1 } else { ix.saturating_sub(1) };
        if let Some(&i) = rows.get(next) {
            let id = log.commits[i].id.clone();
            self.m
                .panel()
                .scroll
                .scroll_to_item(next, ScrollStrategy::Nearest);
            self.select_commit(id, search, cx)
        }
    }
}
