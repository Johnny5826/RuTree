use crate::{
    app::AppView,
    icons::{icon, Icon},
    layout::{panel_height, Split},
    model::{branch_title, filtered, ref_title, time_label, Command, Dialog, Field, Menu, LIMIT},
    theme::Palette as P,
    widgets::{StyleKind::*, *},
};
use gpui::{prelude::*, *};
use rt_core::{Commit, GraphRow, History, LogScope, TabKind};
use std::ops::Range;

pub const ROW: f32 = 27.;
pub fn lane_x(lane: usize) -> f32 {
    8. + lane as f32 * 14.
}
pub fn graph_width(log: &History) -> f32 {
    let max = log
        .graph
        .iter()
        .map(|g| {
            g.tops
                .iter()
                .chain(&g.bottoms)
                .map(|l| l.lane)
                .max()
                .unwrap_or(0)
                .max(g.lane)
        })
        .max()
        .unwrap_or(0);
    (lane_x(max) + 30.).max(150.)
}
#[derive(Debug, PartialEq)]
pub struct Segment {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: usize,
}
pub fn segments(g: &GraphRow) -> Vec<Segment> {
    let mid = ROW / 2.;
    let dot = lane_x(g.lane);
    let mut lines = Vec::new();
    for (current, other, y) in [(&g.tops, &g.bottoms, 0.), (&g.bottoms, &g.tops, mid)] {
        for line in current {
            let x = lane_x(line.lane);
            lines.push(Segment {
                x: x - 1.,
                y,
                w: 2.,
                h: mid + 0.5,
                color: line.color,
            });
            if line.lane != g.lane && !other.iter().any(|o| o.lane == line.lane) {
                lines.push(Segment {
                    x: x.min(dot) - 1.,
                    y: mid - 1.,
                    w: (x - dot).abs() + 2.,
                    h: 2.,
                    color: line.color,
                })
            }
        }
    }
    // First/extra parent lines that were already active on a through-lane need
    // an explicit connector from the dot to that lane.
    for &pl in &g.parent_lanes {
        if pl == g.lane {
            continue;
        }
        let in_bottom = g.bottoms.iter().find(|l| l.lane == pl);
        let in_top = g.tops.iter().any(|l| l.lane == pl);
        if let (true, Some(line)) = (in_top, in_bottom) {
            let x = lane_x(pl);
            lines.push(Segment {
                x: x.min(dot) - 1.,
                y: mid - 1.,
                w: (x - dot).abs() + 2.,
                h: 2.,
                color: line.color,
            });
        }
    }
    lines
}
fn graph(g: &GraphRow, width: f32) -> Div {
    let mut base = div()
        .relative()
        .h(px(ROW))
        .w(px(width))
        .overflow_hidden()
        .flex_none();
    for line in segments(g) {
        base = base.child(
            div()
                .absolute()
                .left(px(line.x))
                .top(px(line.y))
                .w(px(line.w))
                .h(px(line.h))
                .bg(P::lane(line.color)),
        )
    }
    base.child(
        dot(P::lane(g.color), 11.)
            .absolute()
            .left(px(lane_x(g.lane) - 5.5))
            .top(px(8.))
            .border_1()
            .border_color(P::content()),
    )
}
fn author_avatar(c: &Commit) -> Div {
    row()
        .flex_none()
        .justify_center()
        .size(px(34.))
        .rounded_full()
        .bg(P::avatar(&c.author_name))
        .text_color(P::white())
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(c.initials())
}
impl AppView {
    fn history_filter(&self, search: bool, cx: &Context<Self>) -> Div {
        let mut base = bar(if search { 40. } else { 34. });
        if search {
            base = base
                .child(icon(Icon::Search, 16., P::secondary()))
                .child(space().child(self.field(Field::Search)));
            let mut choices = row()
                .flex_none()
                .rounded(px(3.))
                .border_1()
                .border_color(P::strong())
                .overflow_hidden();
            for (i, (value, label)) in
                [(LogScope::All, "所有分支"), (LogScope::Current, "当前分支")]
                    .into_iter()
                    .enumerate()
            {
                let active = value == self.m.scope;
                let base = row()
                    .h(px(23.))
                    .px(px(9.))
                    .text_size(px(12.))
                    .when(active, |d| d.bg(P::accent()).text_color(P::white()))
                    .when(!active, |d| d.bg(P::content()).hover(|s| s.bg(P::hover())))
                    .child(label);
                choices = choices.child(action(
                    ("scope", i),
                    base,
                    self.m.busy.is_none(),
                    cx,
                    move |v, _, cx| {
                        v.m.scope = value;
                        v.search(cx)
                    },
                ))
            }
            return base
                .child(choices)
                .child(self.btn("search-do", "搜索", Primary, Command::Search, cx))
                .child(small(if self.m.search_pending {
                    "正在搜索…".into()
                } else {
                    format!(
                        "{} 个结果",
                        self.m.search.as_ref().map_or(0, |h| h.commits.len())
                    )
                }));
        }
        let repo = self.m.repo.as_ref();
        let label = if let Some(rev) = &self.m.revision {
            if rev.starts_with("refs/tags/") {
                format!("标签 · {}", ref_title(rev))
            } else {
                ref_title(rev).to_string()
            }
        } else if self.m.history_all {
            "所有分支".to_string()
        } else if let Some(r) = repo {
            branch_title(&r.info)
        } else {
            "当前分支".to_string()
        };
        let selector = row()
            .id("history-branch")
            .flex_none()
            .h(px(25.))
            .px(px(8.))
            .gap(px(5.))
            .rounded(px(3.))
            .border_1()
            .border_color(if self.branch_menu_open {
                P::accent()
            } else {
                P::strong()
            })
            .bg(if self.branch_menu_open {
                P::soft()
            } else {
                P::content()
            })
            .text_color(P::text())
            .cursor_pointer()
            .hover(|s| s.bg(P::hover()))
            .child(icon(Icon::Branch, 13., P::accent()))
            .child(text(label).max_w(px(190.)))
            .child(text("▾").text_size(px(11.)).text_color(P::secondary()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    if v.m.busy.is_some() || v.m.revision_pending {
                        return;
                    }
                    v.m.menu = None;
                    v.branch_menu_open = !v.branch_menu_open;
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        base.child(selector)
            .child(space())
            .child(icon(Icon::Search, 14., P::muted()))
            .child(
                div()
                    .w(px(202.))
                    .flex_none()
                    .child(self.field(Field::Filter)),
            )
            .child(self.tool("log-refresh", Icon::Refresh, Command::Refresh, cx))
    }

    fn branch_menu(&self, cx: &Context<Self>) -> Div {
        let repo = self.m.repo.as_ref();
        let enabled = self.m.busy.is_none();
        let selected_rev = self.m.revision.clone();
        let default_current = !self.m.history_all && self.m.revision.is_none();
        let mut list = col()
            .id("history-branch-list")
            .max_h(px(330.))
            .overflow_y_scroll()
            .gap(px(1.));
        let all_checked = self.m.history_all && self.m.revision.is_none();
        let all_row = row()
            .h(px(26.))
            .px(px(7.))
            .gap(px(6.))
            .rounded(px(3.))
            .when(all_checked, |d| d.bg(P::selection()))
            .hover(|s| s.bg(P::hover()))
            .child(div().w(px(14.)).child(if all_checked { "✓" } else { "" }))
            .child(icon(Icon::History, 13., P::secondary()))
            .child(text("所有分支").flex_1());
        list = list.child(action(
            ("history-all", 0usize),
            all_row,
            enabled && !self.m.revision_pending,
            cx,
            |v, _, cx| v.select_history_all(cx),
        ));
        if let Some(repo) = repo {
            let local: Vec<(usize, &rt_core::Branch)> = repo
                .branches
                .iter()
                .enumerate()
                .filter(|(_, b)| !b.is_remote)
                .collect();
            if !local.is_empty() {
                list = list.child(
                    small("本地分支")
                        .px(px(7.))
                        .pt(px(4.))
                        .pb(px(2.))
                        .text_size(px(11.)),
                );
            }
            for (i, b) in local {
                let checked = selected_rev.as_deref() == Some(b.full_ref.as_str())
                    || (b.is_current && default_current);
                let key = b.full_ref.clone();
                let is_current = b.is_current;
                let name = b.display_name();
                let row = row()
                    .h(px(26.))
                    .px(px(7.))
                    .gap(px(6.))
                    .rounded(px(3.))
                    .when(checked, |d| d.bg(P::selection()))
                    .hover(|s| s.bg(P::hover()))
                    .child(div().w(px(14.)).child(if checked { "✓" } else { "" }))
                    .child(icon(Icon::Branch, 13., P::secondary()))
                    .child(
                        text(name)
                            .flex_1()
                            .when(is_current, |d| d.font_weight(FontWeight::SEMIBOLD)),
                    )
                    .when(is_current, |d| {
                        d.child(pill("当前", P::soft(), P::accent()))
                    });
                list = list.child(action(
                    ("history-branch-item", i),
                    row,
                    enabled && !self.m.revision_pending,
                    cx,
                    move |v, _, cx| {
                        let rev = if is_current { None } else { Some(key.clone()) };
                        v.select_history_branch(rev, cx);
                    },
                ));
            }
            let remote: Vec<(usize, &rt_core::Branch)> = repo
                .branches
                .iter()
                .enumerate()
                .filter(|(_, b)| b.is_remote)
                .collect();
            if !remote.is_empty() {
                list = list.child(line().my(px(3.)));
                list = list.child(small("远程分支").px(px(7.)).pb(px(2.)).text_size(px(11.)));
            }
            for (i, b) in remote {
                let checked = selected_rev.as_deref() == Some(b.full_ref.as_str());
                let key = b.full_ref.clone();
                let row = row()
                    .h(px(26.))
                    .px(px(7.))
                    .gap(px(6.))
                    .rounded(px(3.))
                    .when(checked, |d| d.bg(P::selection()))
                    .hover(|s| s.bg(P::hover()))
                    .child(div().w(px(14.)).child(if checked { "✓" } else { "" }))
                    .child(icon(Icon::Cloud, 13., P::secondary()))
                    .child(text(b.display_name()).flex_1());
                list = list.child(action(
                    ("history-remote-item", i),
                    row,
                    enabled && !self.m.revision_pending,
                    cx,
                    move |v, _, cx| v.select_history_branch(Some(key.clone()), cx),
                ));
            }
        }
        div()
            .absolute()
            .top(px(36.))
            .left(px(6.))
            .w(px(276.))
            .p(px(5.))
            .flex()
            .flex_col()
            .rounded(px(4.))
            .border_1()
            .border_color(P::border())
            .bg(P::content())
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(small("选择分支").px(px(7.)).pb(px(3.)).text_size(px(11.)))
            .child(list)
    }

    fn with_branch_menu(&self, mut base: Div, cx: &Context<Self>) -> Div {
        if self.branch_menu_open && self.m.tab() == TabKind::History {
            base = base
                .child(div().absolute().inset_0().occlude().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        v.branch_menu_open = false;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ))
                .child(self.branch_menu(cx));
        }
        base
    }

    pub fn history(&self, w: &Window, cx: &Context<Self>) -> Div {
        let search = self.m.tab() == TabKind::Search;
        let mut base = fill_col().relative().child(self.history_filter(search, cx));
        if search && self.m.search_pending {
            return self.with_branch_menu(base.child(empty("正在搜索提交…")), cx);
        }
        if self.m.revision_pending && !search {
            return self.with_branch_menu(base.child(empty("正在加载历史…")), cx);
        }
        let Some(log) = self.m.log() else {
            return self.with_branch_menu(base.child(empty("没有找到匹配的提交")), cx);
        };
        if log.commits.is_empty() && !search {
            return self.with_branch_menu(
                base.child(
                    fill_col()
                        .items_center()
                        .justify_center()
                        .gap(px(10.))
                        .child(icon(Icon::History, 46., P::muted()))
                        .child(bold("还没有提交").text_size(px(16.)))
                        .child(small("在文件状态页暂存变更，创建首次提交。"))
                        .child(self.btn(
                            "first",
                            "前往文件状态",
                            Primary,
                            Command::Tab(TabKind::FileStatus),
                            cx,
                        )),
                ),
                cx,
            );
        }
        let query = if search {
            String::new()
        } else {
            self.value(Field::Filter, cx)
        };
        let rows = filtered(log, &query);
        if rows.is_empty() {
            return self.with_branch_menu(base.child(empty("没有找到匹配的提交")), cx);
        }
        let ui = &self.m.config.ui;
        let gw = if ui.show_graph { graph_width(log) } else { 0. };
        let head = header()
            .when(gw > 0., |d| d.child(text("提交图").w(px(gw)).flex_none()))
            .child(text("描述").flex_1())
            .child(text("作者").w(px(130.)).flex_none())
            .child(text("日期").w(px(132.)).flex_none())
            .child(text("提交").w(px(74.)).flex_none());
        let list = uniform_list(
            "history-rows",
            rows.len(),
            cx.processor(move |v, range: Range<usize>, _, cx| {
                range
                    .filter_map(|ix| {
                        let index = *rows.get(ix)?;
                        let log = v.m.log()?;
                        let c = log.commits.get(index)?;
                        let selected = v.m.panel().id == c.id;
                        let id = c.id.clone();
                        let right = id.clone();
                        let mut item = selectable(selected, ROW).relative().w_full();
                        if gw > 0. {
                            item = item.child(if let Some(g) = log.graph.get(index) {
                                graph(g, gw)
                            } else {
                                div().w(px(gw)).flex_none()
                            })
                        }
                        let mut desc = row().gap(px(4.)).flex_1().overflow_hidden();
                        for r in &c.refs {
                            desc = desc.child(badge(r))
                        }
                        item = item
                            .child(
                                desc.child(
                                    text(c.summary.clone())
                                        .when(c.is_head, |d| d.font_weight(FontWeight::SEMIBOLD)),
                                ),
                            )
                            .child(
                                text(c.author_name.clone())
                                    .w(px(130.))
                                    .flex_none()
                                    .text_size(px(12.5)),
                            )
                            .child(
                                small(time_label(c.author_time, &c.author_date))
                                    .w(px(132.))
                                    .flex_none(),
                            )
                            .child(code(c.short_id.clone()).w(px(74.)).flex_none())
                            .when(selected, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .h_full()
                                        .w(px(2.5))
                                        .bg(P::accent()),
                                )
                            });
                        Some(
                            item.id(("commit", index))
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    w.focus(&v.focus, cx);
                                    if v.m.panel().id != id {
                                        v.select_commit(id.clone(), search, cx)
                                    }
                                }))
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |v, e, w, cx| {
                                        if v.m.panel().id != right {
                                            v.select_commit(right.clone(), search, cx)
                                        }
                                        v.context(Menu::Commit, e, w, cx)
                                    }),
                                ),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.m.panel().scroll)
        .size_full();
        let h = panel_height(w) - if search { 6. } else { 0. };
        let mut top = col()
            .h(px(h * ui.history_split))
            .flex_none()
            .overflow_hidden()
            .child(head)
            .child(fill_col().child(list));
        if log.commits.len() >= LIMIT {
            top = top.child(small("仅显示最近 1000 条提交").text_center().flex_none())
        }
        let available = f32::from(w.viewport_size().width)
            - if ui.show_sidebar {
                ui.sidebar_width + 4.
            } else {
                0.
            };
        let width = ui.details_width.min((available - 330.).max(260.));
        let detail = col()
            .w(px(width))
            .h_full()
            .flex_none()
            .overflow_hidden()
            .child(self.detail(cx));
        base = base
            .child(top)
            .child(self.splitter(Split::History, cx))
            .child(
                row()
                    .items_stretch()
                    .min_h_0()
                    .flex_1()
                    .overflow_hidden()
                    .child(detail)
                    .child(self.splitter(Split::Detail, cx))
                    .child(self.diff(cx)),
            );
        self.with_branch_menu(base, cx)
    }
    fn detail(&self, cx: &Context<Self>) -> Div {
        let panel = self.m.panel();
        let detail = match &panel.detail {
            None => return empty("正在加载提交详情…"),
            Some(Err(e)) => return empty(e.clone()).text_color(P::error()),
            Some(Ok(d)) => d,
        };
        let c = &detail.commit;
        let mut info = col()
            .flex_none()
            .h(px(184.))
            .max_h(relative(0.59))
            .id("commit-info")
            .overflow_y_scroll()
            .track_scroll(&self.info_scroll)
            .py(px(8.))
            .px(px(11.))
            .gap(px(3.))
            .child(
                row().gap(px(8.)).flex_none().child(author_avatar(c)).child(
                    col()
                        .flex_1()
                        .child(
                            row()
                                .gap(px(7.))
                                .child(bold(c.author_name.clone()))
                                .child(small(c.author_date.clone())),
                        )
                        .child(small(c.author_email.clone())),
                ),
            )
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .child(c.summary.clone()),
            );
        if !c.body.trim().is_empty() && c.body.trim() != c.summary.trim() {
            info = info.child(note(c.body.clone()).flex_none())
        }
        let mut parents = row().flex_none().gap(px(4.)).child(small("父提交"));
        for (i, parent) in c.parents.iter().enumerate() {
            let id = parent.clone();
            parents = parents.child(action(
                ("parent", i),
                code(parent.chars().take(7).collect::<String>()).text_color(P::accent()),
                true,
                cx,
                move |v, _, cx| v.copy(id.clone(), cx),
            ))
        }
        if c.parents.len() > 1 {
            parents = parents.child(pill("合并提交", P::soft(), P::accent()))
        }
        if !c.parents.is_empty() {
            info = info.child(parents)
        }
        info = info
            .child(
                row()
                    .flex_none()
                    .gap(px(6.))
                    .child(small("提交者"))
                    .child(small(c.committer_name.clone())),
            )
            .child(
                row()
                    .flex_none()
                    .gap(px(4.))
                    .child(code(c.id.clone()).flex_1())
                    .child(self.tool("copy-hash", Icon::Copy, Command::CopyId, cx)),
            );
        if let Some(commit) = self.m.commit() {
            if !commit.refs.is_empty() {
                info = info.child(
                    row()
                        .flex_none()
                        .flex_wrap()
                        .gap(px(3.))
                        .children(commit.refs.iter().map(badge)),
                )
            }
        }
        let mut tools = bar(29.).gap(px(2.)).px(px(5.));
        for (i, (label, cmd)) in [
            ("创建分支", Command::Show(Dialog::Branch)),
            ("创建标签", Command::Show(Dialog::Tag)),
            ("拣选", Command::Pick),
            ("重置…", Command::Show(Dialog::Reset)),
        ]
        .into_iter()
        .enumerate()
        {
            tools = tools.child(
                self.btn(("detail-btn", i), label, Quiet, cmd, cx)
                    .text_color(P::accent())
                    .h(px(23.)),
            )
        }
        let mut files = col()
            .flex_1()
            .id("commit-files")
            .overflow_y_scroll()
            .track_scroll(&self.files_scroll);
        for (i, f) in detail.files.iter().enumerate() {
            let file = f.clone();
            let selected = panel.preview.file.as_ref() == Some(f);
            let base = selectable(selected, 25.)
                .child(file_label(f))
                .child(stats(f.additions, f.deletions));
            files = files.child(action(
                ("detail-file", i),
                base,
                true,
                cx,
                move |v, _, cx| v.load_diff(file.clone(), v.m.tab(), cx),
            ))
        }
        fill_col()
            .child(info)
            .child(tools)
            .child(header().child(format!("变更的文件 ({})", detail.files.len())))
            .child(files)
    }
}
