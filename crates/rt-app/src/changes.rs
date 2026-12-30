//! SourceTree-style "File Status" / commit page:
//! toolbar (pending filter + sort + search) · 50/50 staged/pending lists and diff ·
//! full-width commit panel at the bottom (identity, message box, push/amend, commit).
use crate::{
    app::AppView,
    icons::{icon, Icon},
    model::{Command, Field, Menu},
    ops::Operation,
    theme::Palette as P,
    widgets::{StyleKind::*, *},
};
use gpui::{prelude::*, *};
use rt_core::{FileChange, FileStatus, RepoSnapshot, RepoState, TabKind, WorkingStatus};

const ROW: f32 = 28.;
const MSG_BOX_H: f32 = 70.;
const PANEL_H: f32 = 142.;

fn badge_style(status: &FileStatus) -> (&'static str, Rgba) {
    match status {
        FileStatus::Added => ("+", P::success()),
        FileStatus::Modified => ("✓", rgb(0xf0a31a)),
        FileStatus::Deleted => ("−", P::error()),
        FileStatus::Renamed => ("R", P::purple()),
        FileStatus::Copied => ("C", P::cyan()),
        FileStatus::TypeChange => ("T", P::secondary()),
        FileStatus::Untracked => ("?", rgb(0x7a52c7)),
        FileStatus::Conflicted => ("!", P::error()),
        FileStatus::Unknown => ("?", P::muted()),
    }
}

fn work_badge(status: &FileStatus) -> Div {
    let (letter, bg) = badge_style(status);
    row()
        .flex_none()
        .justify_center()
        .size(px(15.))
        .rounded(px(3.))
        .bg(bg)
        .text_color(P::white())
        .text_size(px(10.5))
        .line_height(px(15.))
        .font_weight(FontWeight::BOLD)
        .child(letter)
}

fn matches_query(f: &FileChange, q: &str) -> bool {
    q.is_empty()
        || f.path.to_lowercase().contains(q)
        || f.old_path
            .as_ref()
            .is_some_and(|o| o.to_lowercase().contains(q))
}

fn sort_files(files: &mut [FileChange], sort: u8, desc: bool) {
    match sort {
        1 => files.sort_by_key(|f| {
            (
                f.path.rsplit('/').next().unwrap_or(&f.path).to_lowercase(),
                f.path.to_lowercase(),
            )
        }),
        2 => files.sort_by_key(|f| f.path.to_lowercase()),
        _ => {}
    }
    if desc {
        files.reverse();
    }
}

/// Pending (unstaged + untracked + conflicted) files in SourceTree's grouped order.
pub fn pending_files(status: &WorkingStatus, query: &str, sort: u8, desc: bool) -> Vec<FileChange> {
    let q = query.trim().to_lowercase();
    let mut files: Vec<FileChange> = status
        .conflicts
        .iter()
        .chain(&status.unstaged)
        .chain(&status.untracked)
        .filter(|f| matches_query(f, &q))
        .cloned()
        .collect();
    sort_files(&mut files, sort, desc);
    files
}

pub fn staged_files(status: &WorkingStatus, query: &str, sort: u8, desc: bool) -> Vec<FileChange> {
    let q = query.trim().to_lowercase();
    let mut files: Vec<FileChange> = status
        .staged
        .iter()
        .filter(|f| matches_query(f, &q))
        .cloned()
        .collect();
    sort_files(&mut files, sort, desc);
    files
}

fn sort_caption(sort: u8, desc: bool) -> String {
    let mode = match sort {
        1 => "名称",
        2 => "路径",
        _ => "状态",
    };
    format!(
        "待定的文件，已依照文件{}{}排序 ▾",
        mode,
        if desc { "倒序" } else { "" }
    )
}

impl AppView {
    fn work_row(
        &self,
        row_id: &'static str,
        btn_id: &'static str,
        i: usize,
        file: &FileChange,
        enabled: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let selected = self.m.working.file.as_ref() == Some(file);
        let target = file.clone();
        let right = file.clone();
        let path = file.path.clone();
        let staged = file.staged;
        let base = selectable(selected, ROW)
            .pl(px(8.))
            .pr(px(5.))
            .gap(px(6.))
            .child(work_badge(&file.status))
            .child(text(file.display_path()).flex_1().text_size(px(12.5)))
            .child(
                button(
                    (btn_id, i),
                    if staged { "−" } else { "+" },
                    Quiet,
                    enabled,
                    cx,
                    move |v, _, cx| v.perform(Operation::Stage(path.clone(), !staged), cx),
                )
                .w(px(22.))
                .h(px(22.))
                .px(px(0.))
                .flex_none()
                .text_size(px(15.))
                .text_color(P::secondary()),
            );
        base.id((row_id, i))
            .on_click(cx.listener(move |v, _, w, cx| {
                w.focus(&v.focus, cx);
                v.load_diff(target.clone(), TabKind::FileStatus, cx)
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e, w, cx| {
                    v.load_diff(right.clone(), TabKind::FileStatus, cx);
                    v.context(Menu::Work, e, w, cx)
                }),
            )
    }

    fn small_button(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        enabled: bool,
        cx: &Context<Self>,
        f: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
    ) -> Stateful<Div> {
        button(id, label, Normal, enabled, cx, f)
            .h(px(21.))
            .px(px(7.))
            .text_size(px(11.5))
    }

    fn work_bar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let search_focused = self
            .field(Field::WorkSearch)
            .read(cx)
            .focus_handle(cx)
            .is_focused(w);
        let search_box = row()
            .w(px(186.))
            .h(px(24.))
            .flex_none()
            .gap(px(4.))
            .pr(px(6.))
            .rounded(px(2.))
            .border_1()
            .border_color(if search_focused {
                P::accent()
            } else {
                P::strong()
            })
            .bg(P::content())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.field(Field::WorkSearch)),
            )
            .child(icon(Icon::Search, 14., P::muted()));
        bar(32.)
            .px(px(6.))
            .gap(px(4.))
            .child(
                button(
                    "work-sort",
                    sort_caption(self.work_sort, self.work_desc),
                    Normal,
                    true,
                    cx,
                    |v, _, _| v.work_sort = (v.work_sort + 1) % 3,
                )
                .h(px(24.))
                .px(px(8.))
                .text_size(px(11.5)),
            )
            .child(
                button("work-desc", "⇅", Normal, true, cx, |v, _, _| {
                    v.work_desc = !v.work_desc
                })
                .w(px(27.))
                .h(px(24.))
                .px(px(0.))
                .text_size(px(13.)),
            )
            .child(space())
            .child(search_box)
    }

    fn commit_message_box(&self, w: &Window, cx: &Context<Self>) -> Div {
        let focused = [Field::Title, Field::Body]
            .iter()
            .any(|k| self.field(*k).read(cx).focus_handle(cx).is_focused(w));
        col()
            .w_full()
            .h(px(MSG_BOX_H))
            .flex_none()
            .rounded(px(2.))
            .border_1()
            .border_color(if focused { P::accent() } else { P::strong() })
            .bg(P::content())
            .overflow_hidden()
            .child(self.field(Field::Title))
            .child(self.field(Field::Body))
    }

    fn commit_panel(&self, repo: &RepoSnapshot, w: &Window, cx: &Context<Self>) -> Div {
        let enabled = self.m.busy.is_none();
        let info = &repo.info;
        let head = repo
            .history
            .commits
            .iter()
            .find(|c| c.is_head || c.id == info.head_full);
        let (author, author_color) = match (&info.user_name, &info.user_email) {
            (Some(name), Some(email)) => (format!("{name} <{email}>"), P::text()),
            (Some(name), None) => (name.clone(), P::text()),
            (None, Some(email)) => (format!("<{email}>"), P::text()),
            (None, None) => ("未配置 Git 用户身份".to_string(), P::muted()),
        };
        let remote = info.default_remote.clone();
        let branch = info.current_branch.clone();
        let can_push = enabled
            && remote.is_some()
            && branch.is_some()
            && !info.is_empty
            && info.state == RepoState::Normal;
        let push_label = match (&remote, &branch) {
            (Some(r), Some(b)) => format!("立即推送变更到 {r}/{b}"),
            _ => "立即推送变更（未配置远程）".to_string(),
        };
        let can_fill = enabled && head.is_some();
        let author_row = row()
            .h(px(26.))
            .flex_none()
            .child(bold(author).text_size(px(12.5)).text_color(author_color))
            .child(space())
            .child(action(
                "commit-history",
                row()
                    .size(px(24.))
                    .justify_center()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(P::strong())
                    .bg(P::content())
                    .hover(|s| s.bg(P::hover()))
                    .child(icon(Icon::History, 13., P::secondary())),
                can_fill,
                cx,
                |v, _, cx| {
                    let Some(c) = v.m.repo.as_ref().and_then(|r| {
                        r.history
                            .commits
                            .iter()
                            .find(|c| c.is_head || c.id == r.info.head_full)
                    }) else {
                        return;
                    };
                    let (summary, body) = (c.summary.clone(), c.body.clone());
                    v.set(Field::Title, summary, cx);
                    v.set(Field::Body, body, cx);
                    v.toast("已填入最近一次提交说明", false, cx);
                },
            ))
            .child(
                button(
                    "commit-options",
                    "提交选项... ▾",
                    Normal,
                    enabled,
                    cx,
                    |v, _, _| v.work_options_open = !v.work_options_open,
                )
                .h(px(22.))
                .px(px(7.))
                .text_size(px(11.5)),
            );
        let bottom_row = row()
            .h(px(26.))
            .flex_none()
            .gap(px(14.))
            .child(check(
                "push-after",
                push_label,
                self.m.push_after_commit && can_push,
                can_push,
                cx,
                |v, _, _| v.m.push_after_commit = !v.m.push_after_commit,
            ))
            .child(check(
                "amend",
                "修改最后一次提交",
                self.m.amend,
                enabled && !info.is_empty && info.state == RepoState::Normal,
                cx,
                |v, _, _| v.m.amend = !v.m.amend,
            ))
            .child(space())
            .child(
                self.btn("commit", "提交", Primary, Command::Commit, cx)
                    .h(px(24.))
                    .w(px(76.))
                    .text_size(px(12.)),
            );
        col()
            .flex_none()
            .w_full()
            .h(px(PANEL_H))
            .bg(P::window())
            .border_t_1()
            .border_color(P::strong())
            .px(px(12.))
            .py(px(6.))
            .gap(px(4.))
            .child(author_row)
            .child(self.commit_message_box(w, cx))
            .child(bottom_row)
    }

    fn commit_options(&self, repo: &RepoSnapshot, cx: &Context<Self>) -> Div {
        let enabled = self.m.busy.is_none();
        col()
            .absolute()
            .right(px(14.))
            .bottom(px(PANEL_H + 6.))
            .w(px(236.))
            .p(px(6.))
            .gap(px(2.))
            .rounded(px(4.))
            .border_1()
            .border_color(P::border())
            .bg(P::content())
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(small("提交选项").px(px(4.)).pb(px(2.)).text_size(px(11.)))
            .child(check(
                "opt-stage-all",
                "提交前暂存全部更改",
                self.m.stage_all,
                enabled && repo.status.conflicts.is_empty(),
                cx,
                |v, _, _| v.m.stage_all = !v.m.stage_all,
            ))
            .child(check(
                "opt-amend",
                "修改最后一次提交",
                self.m.amend,
                enabled && !repo.info.is_empty && repo.info.state == RepoState::Normal,
                cx,
                |v, _, _| v.m.amend = !v.m.amend,
            ))
            .child(line().my(px(3.)))
            .child(
                button(
                    "opt-clear",
                    "清空提交说明",
                    Quiet,
                    enabled,
                    cx,
                    |v, _, cx| {
                        v.set(Field::Title, "", cx);
                        v.set(Field::Body, "", cx);
                        v.work_options_open = false;
                    },
                )
                .h(px(24.))
                .px(px(4.))
                .justify_start()
                .text_size(px(12.)),
            )
    }

    pub fn changes(&self, repo: &RepoSnapshot, w: &Window, cx: &Context<Self>) -> Div {
        let status = &repo.status;
        let enabled = self.m.busy.is_none();
        let query = self.value(Field::WorkSearch, cx);
        let staged = staged_files(status, &query, self.work_sort, self.work_desc);
        let pending = pending_files(status, &query, self.work_sort, self.work_desc);
        let selected = self.m.working.file.clone();

        let can_unstage_all = enabled && !status.staged.is_empty();
        let selected_staged = selected.as_ref().filter(|f| f.staged).cloned();
        let can_unstage_selected = enabled && selected_staged.is_some();
        let unstaged_paths: Vec<String> = status
            .unstaged
            .iter()
            .chain(&status.untracked)
            .map(|f| f.path.clone())
            .collect();
        let can_stage_all = enabled && status.conflicts.is_empty() && !unstaged_paths.is_empty();
        let selected_pending = selected.as_ref().filter(|f| !f.staged).cloned();
        let can_stage_selected = enabled && selected_pending.is_some();

        let staged_header = header()
            .h(px(26.))
            .px(px(8.))
            .gap(px(4.))
            .child(bold(format!("已暂存文件 ({} 文件)", staged.len())).text_size(px(12.)))
            .child(space())
            .child(self.small_button(
                "unstage-all",
                "取消所有暂存",
                can_unstage_all,
                cx,
                |v, _, cx| v.perform(Operation::StageAll(false), cx),
            ))
            .child(self.small_button(
                "unstage-selected",
                "取消选定暂存",
                can_unstage_selected,
                cx,
                move |v, _, cx| {
                    if let Some(path) = &selected_staged {
                        v.perform(Operation::Stage(path.path.clone(), false), cx)
                    }
                },
            ));
        let pending_header = header()
            .h(px(26.))
            .px(px(8.))
            .gap(px(4.))
            .child(bold(format!("未暂存文件 ({} 文件)", pending.len())).text_size(px(12.)))
            .child(space())
            .child(self.small_button(
                "stage-all",
                "暂存所有",
                can_stage_all,
                cx,
                move |v, _, cx| v.perform(Operation::StageMany(unstaged_paths.clone(), true), cx),
            ))
            .child(self.small_button(
                "stage-selected",
                "暂存所选",
                can_stage_selected,
                cx,
                move |v, _, cx| {
                    if let Some(path) = &selected_pending {
                        v.perform(Operation::Stage(path.path.clone(), true), cx)
                    }
                },
            ));

        let mut staged_list = col()
            .id("work-staged-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for (i, file) in staged.iter().enumerate() {
            staged_list =
                staged_list.child(self.work_row("staged-row", "staged-btn", i, file, enabled, cx));
        }
        let mut pending_list = col()
            .id("work-pending-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for (i, file) in pending.iter().enumerate() {
            pending_list = pending_list.child(self.work_row(
                "pending-row",
                "pending-btn",
                i,
                file,
                enabled,
                cx,
            ));
        }
        let left = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(P::content())
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(staged_header)
                    .child(staged_list),
            )
            .child(div().h(px(1.)).flex_none().bg(P::border()))
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(pending_header)
                    .child(pending_list),
            );
        let right = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .border_l_1()
            .border_color(P::border())
            .child(self.diff(cx));

        let mut root = fill_col()
            .relative()
            .bg(P::content())
            .child(self.work_bar(w, cx));
        if !self.m.failure.is_empty() || !status.conflicts.is_empty() {
            let msg = if self.m.failure.is_empty() {
                "存在未解决的冲突：请解决冲突标记，然后点击文件右侧的 + 标记为已解决。".into()
            } else {
                self.m.failure.clone()
            };
            root = root.child(
                bar(30.)
                    .bg(P::del_bg())
                    .child(text(msg).flex_1().text_color(P::del_text())),
            );
        }
        root = root
            .child(
                row()
                    .items_stretch()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(left)
                    .child(right),
            )
            .child(self.commit_panel(repo, w, cx));
        if self.work_options_open {
            root = root
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|v, _, _, cx| {
                                v.work_options_open = false;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|v, _, _, cx| {
                                v.work_options_open = false;
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(self.commit_options(repo, cx));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::{pending_files, sort_caption, staged_files};
    use rt_core::{FileChange, FileStatus, WorkingStatus};

    fn change(path: &str, status: FileStatus, staged: bool) -> FileChange {
        FileChange {
            path: path.into(),
            old_path: None,
            status,
            staged,
            additions: 0,
            deletions: 0,
        }
    }

    #[test]
    fn pending_groups_conflicts_then_unstaged_then_untracked() {
        let status = WorkingStatus {
            staged: vec![change("staged.rs", FileStatus::Added, true)],
            unstaged: vec![change("src/main.rs", FileStatus::Modified, false)],
            conflicts: vec![change("conflict.txt", FileStatus::Conflicted, false)],
            untracked: vec![change("docs/new.md", FileStatus::Untracked, false)],
        };
        let pending = pending_files(&status, "", 0, false);
        let paths: Vec<&str> = pending.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["conflict.txt", "src/main.rs", "docs/new.md"]);
        let staged = staged_files(&status, "", 0, false);
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].path, "staged.rs");
    }

    #[test]
    fn search_filters_by_path_and_old_path() {
        let mut renamed = change("new/name.rs", FileStatus::Renamed, false);
        renamed.old_path = Some("old/name.rs".into());
        let status = WorkingStatus {
            staged: vec![renamed.clone()],
            unstaged: vec![change("src/main.rs", FileStatus::Modified, false)],
            conflicts: vec![],
            untracked: vec![change("docs/new.md", FileStatus::Untracked, false)],
        };
        assert_eq!(pending_files(&status, "NEW", 0, false).len(), 1);
        assert_eq!(pending_files(&status, "main", 0, false).len(), 1);
        assert_eq!(pending_files(&status, "missing", 0, false).len(), 0);
        assert_eq!(staged_files(&status, "old/name", 0, false).len(), 1);
    }

    #[test]
    fn sorting_modes_and_direction() {
        let status = WorkingStatus {
            staged: vec![],
            unstaged: vec![
                change("src/zeta.rs", FileStatus::Modified, false),
                change("alpha.rs", FileStatus::Modified, false),
            ],
            conflicts: vec![],
            untracked: vec![change("docs/beta.md", FileStatus::Untracked, false)],
        };
        let by_name: Vec<String> = pending_files(&status, "", 1, false)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(by_name, vec!["alpha.rs", "docs/beta.md", "src/zeta.rs"]);
        let by_name_desc: Vec<String> = pending_files(&status, "", 1, true)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(
            by_name_desc,
            vec!["src/zeta.rs", "docs/beta.md", "alpha.rs"]
        );
        let by_path: Vec<String> = pending_files(&status, "", 2, false)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(by_path, vec!["alpha.rs", "docs/beta.md", "src/zeta.rs"]);
        let status_desc: Vec<String> = pending_files(&status, "", 0, true)
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(status_desc, vec!["docs/beta.md", "alpha.rs", "src/zeta.rs"]);
    }

    #[test]
    fn sort_caption_matches_source_tree_wording() {
        assert_eq!(sort_caption(0, false), "待定的文件，已依照文件状态排序 ▾");
        assert_eq!(sort_caption(1, false), "待定的文件，已依照文件名称排序 ▾");
        assert_eq!(
            sort_caption(2, true),
            "待定的文件，已依照文件路径倒序排序 ▾"
        );
    }
}
