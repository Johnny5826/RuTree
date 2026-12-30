use crate::{
    app::AppView,
    icons::{icon, logo, Icon},
    model::{Command, Dialog, Field, Menu},
    repository::Open,
    theme::Palette as P,
    widgets::{StyleKind::*, *},
};
use gpui::{prelude::*, *};
use rt_core::Bookmark;

pub fn matches_filter(text: &str, query: &str) -> bool {
    query.is_empty() || text.to_lowercase().contains(&query.to_lowercase())
}
pub fn bookmarks(entries: &[Bookmark], query: &str) -> Vec<usize> {
    let mut ids: Vec<_> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            (matches_filter(&b.name, query) || matches_filter(&b.path.to_string_lossy(), query))
                .then_some(i)
        })
        .collect();
    ids.sort_by_key(|&i| entries[i].group.as_deref());
    ids
}
fn group(name: impl Into<SharedString>, count: usize) -> Div {
    row()
        .h(px(28.))
        .flex_none()
        .px(px(12.))
        .text_size(px(11.5))
        .text_color(P::secondary())
        .child(bold(name))
        .child(space())
        .child(text(count.to_string()).text_color(P::muted()))
}
impl AppView {
    fn bookmark_row(&self, i: usize, cx: &Context<Self>) -> Stateful<Div> {
        let b = &self.m.config.bookmarks[i];
        let path = b.path.clone();
        let active = self.m.config.selected_repo.as_ref() == Some(&path);
        selectable(active, 44.)
            .border_l(px(2.5))
            .border_color(if active { P::accent() } else { P::sidebar() })
            .child(icon(
                Icon::Repo,
                19.,
                if active { P::accent() } else { P::secondary() },
            ))
            .child(
                col()
                    .flex_1()
                    .child(
                        text(b.name.clone()).when(active, |d| d.font_weight(FontWeight::SEMIBOLD)),
                    )
                    .child(small(path.to_string_lossy().into_owned()).text_size(px(11.5))),
            )
            .id(("bookmark", i))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e, w, cx| v.context(Menu::Bookmark(i), e, w, cx)),
            )
            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                w.focus(&v.focus, cx);
                if !active || e.click_count() >= 2 {
                    v.open(Open::Existing(path.clone()), cx)
                }
            }))
    }
    pub fn sidebar(&self, cx: &Context<Self>) -> Div {
        let query = self.value(Field::Tree, cx);
        let query = query.trim();
        let config = &self.m.config;
        let ids = bookmarks(&config.bookmarks, query);
        let mut pane = col()
            .h_full()
            .w(px(config.ui.sidebar_width))
            .flex_none()
            .bg(P::sidebar())
            .overflow_hidden()
            .child(
                row()
                    .h(px(36.))
                    .flex_none()
                    .pl(px(12.))
                    .pr(px(5.))
                    .child(bold("书签")),
            )
            .child(
                row()
                    .mx(px(9.))
                    .mb(px(8.))
                    .gap(px(5.))
                    .flex_none()
                    .child(icon(Icon::Search, 14., P::muted()))
                    .child(div().flex_1().min_w_0().child(self.field(Field::Tree))),
            );
        let mut list = col()
            .id("bookmarks")
            .flex_none()
            .max_h(relative(if self.m.repo.is_some() { 0.36 } else { 0.81 }))
            .overflow_y_scroll();
        if config.bookmarks.is_empty() {
            list = list.child(
                col()
                    .items_center()
                    .py(px(14.))
                    .gap(px(4.))
                    .child(icon(Icon::Repo, 26., P::muted()))
                    .child(small("还没有仓库书签"))
                    .child(small("通过「文件」菜单添加、克隆或新建仓库").text_size(px(11.))),
            )
        } else if ids.is_empty() {
            list = list.child(small("没有匹配的书签").mx(px(12.)).my(px(9.)))
        }
        let mut previous = None;
        for i in ids {
            let current = config.bookmarks[i].group.as_deref();
            if previous != current {
                if let Some(label) = current {
                    list = list.child(
                        small(label.to_owned())
                            .mx(px(12.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                }
                previous = current
            }
            list = list.child(self.bookmark_row(i, cx));
        }
        pane = pane.child(list);
        let Some(repo) = &self.m.repo else {
            return pane;
        };
        let mut tree = col()
            .flex_1()
            .id("refs-tree")
            .overflow_y_scroll()
            .py(px(5.));
        for remote in [false, true] {
            let branches = repo
                .branches
                .iter()
                .enumerate()
                .filter(|(_, b)| b.is_remote == remote && matches_filter(&b.display_name(), query))
                .collect::<Vec<_>>();
            tree = tree.child(group(if remote { "远程" } else { "分支" }, branches.len()));
            for (i, b) in branches {
                let rev = b.full_ref.clone();
                let name = b.display_name();
                let current = b.is_current;
                let selected = self.m.revision.as_ref() == Some(&rev);
                let row = selectable(false, 25.)
                    .pl(px(21.))
                    .gap(px(8.))
                    .when(selected, |d| d.bg(P::soft()).text_color(P::accent()))
                    .child(
                        row()
                            .w(px(15.))
                            .flex_none()
                            .justify_center()
                            .when(remote, |d| d.child(icon(Icon::Cloud, 14., P::secondary())))
                            .when(!remote, |d| {
                                d.child(
                                    dot(if current { P::accent() } else { P::content() }, 9.)
                                        .border_1()
                                        .border_color(if current {
                                            P::accent()
                                        } else {
                                            P::strong()
                                        }),
                                )
                            }),
                    )
                    .child(
                        text(name.clone())
                            .flex_1()
                            .when(current, |d| d.font_weight(FontWeight::SEMIBOLD)),
                    )
                    .when(current, |d| d.child(pill("当前", P::soft(), P::accent())))
                    .id(("side-branch", i))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e, w, cx| {
                            if let Some(b) = v.m.repo.as_ref().and_then(|r| r.branches.get(i)) {
                                v.m.selected.branch = b.full_ref.clone()
                            }
                            v.context(Menu::Branch, e, w, cx)
                        }),
                    )
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        v.m.selected.branch = rev.clone();
                        if e.click_count() >= 2 && !current {
                            v.checkout(name.clone(), remote, cx)
                        } else {
                            v.revision(Some(rev.clone()), cx)
                        }
                    }));
                tree = tree.child(row)
            }
        }
        let tags = repo
            .tags
            .iter()
            .enumerate()
            .filter(|(_, t)| matches_filter(&t.name, query))
            .collect::<Vec<_>>();
        tree = tree.child(group("标签", tags.len()));
        for (i, t) in tags {
            let name = t.name.clone();
            let rev = t.full_ref.clone();
            let selected = self.m.revision.as_ref() == Some(&rev);
            tree = tree.child(action(
                ("side-tag", i),
                selectable(false, 25.)
                    .pl(px(21.))
                    .gap(px(8.))
                    .when(selected, |d| d.bg(P::soft()).text_color(P::accent()))
                    .child(icon(Icon::Tag, 14., P::warning()))
                    .child(text(name.clone())),
                true,
                cx,
                move |v, _, cx| {
                    v.m.selected.tag = name.clone();
                    v.revision(Some(rev.clone()), cx)
                },
            ))
        }
        pane.child(line().mt(px(9.))).child(tree)
    }
    pub fn welcome(&self, cx: &Context<Self>) -> Div {
        let mut base = fill_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(logo(72.))
            .child(
                bold("欢迎使用 RuTree")
                    .text_size(px(25.))
                    .line_height(px(35.)),
            )
            .child(small(self.m.busy.unwrap_or(
                "打开本地 Git 仓库，或从远程克隆项目，开始管理代码。",
            )))
            .child(
                row()
                    .gap(px(10.))
                    .my(px(9.))
                    .child(self.btn(
                        "welcome-clone",
                        "克隆仓库",
                        Primary,
                        Command::Show(Dialog::Clone),
                        cx,
                    ))
                    .child(self.btn(
                        "welcome-add",
                        "添加仓库",
                        Normal,
                        Command::Show(Dialog::Add),
                        cx,
                    ))
                    .child(self.btn(
                        "welcome-init",
                        "新建仓库",
                        Normal,
                        Command::Show(Dialog::Init),
                        cx,
                    )),
            );
        if !self.m.config.bookmarks.is_empty() {
            let mut recent = col()
                .w(px(490.))
                .max_h(px(192.))
                .id("recent")
                .overflow_y_scroll()
                .child(header().child("最近的仓库"));
            for (i, b) in self.m.config.bookmarks.iter().enumerate().rev().take(10) {
                let path = b.path.clone();
                recent = recent.child(action(
                    ("recent-row", i),
                    selectable(false, 34.)
                        .child(icon(Icon::Repo, 16., P::accent()))
                        .child(bold(b.name.clone()))
                        .child(small(path.to_string_lossy().into_owned())),
                    self.m.busy.is_none(),
                    cx,
                    move |v, _, cx| v.open(Open::Existing(path.clone()), cx),
                ))
            }
            base = base.child(recent)
        }
        base
    }
}
