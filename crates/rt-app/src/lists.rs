use crate::{
    app::AppView,
    icons::{icon, Icon},
    model::{time_label, Command, Dialog, Field, Menu},
    sidebar::matches_filter,
    theme::Palette as P,
    widgets::{StyleKind::*, *},
};
use gpui::{prelude::*, *};
use rt_core::{RepoSnapshot, TabKind};

fn cell(s: impl Into<SharedString>, width: f32) -> Div {
    text(s).w(px(width)).flex_none()
}
fn headings(cols: &[(&'static str, f32)]) -> Div {
    let mut base = header();
    for &(name, width) in cols {
        base = base.child(if width == 0. {
            text(name).flex_1()
        } else {
            cell(name, width)
        })
    }
    base
}
impl AppView {
    pub fn lists(&self, r: &RepoSnapshot, cx: &Context<Self>) -> Div {
        use Command::*;
        let tab = self.m.tab();
        let (title, actions, field, empty_text): (_, Vec<(&str, Command)>, _, _) = match tab {
            TabKind::Branches => (
                "分支",
                vec![
                    ("新建分支", Show(Dialog::Branch)),
                    ("检出", Checkout),
                    ("合并到当前分支", Show(Dialog::Merge)),
                    ("变基", Show(Dialog::Rebase)),
                    ("重命名", Show(Dialog::Rename)),
                    ("删除", DeleteBranch),
                ],
                Field::Branches,
                "还没有分支",
            ),
            TabKind::Tags => (
                "标签",
                vec![
                    ("新建标签", Show(Dialog::Tag)),
                    ("删除", DeleteTag),
                    ("检出（游离）", Detach),
                    ("在历史中查看", TagHistory),
                ],
                Field::Tags,
                "还没有标签",
            ),
            TabKind::Remotes => (
                "远程",
                vec![
                    ("添加远程", Show(Dialog::AddRemote)),
                    ("获取", Show(Dialog::Fetch)),
                    ("推送", Show(Dialog::Push)),
                ],
                Field::Remotes,
                "还没有远程，点击「添加远程」连接仓库。",
            ),
            _ => (
                "储藏",
                vec![
                    ("储藏更改…", Show(Dialog::Stash)),
                    ("应用", Apply),
                    ("弹出", Pop),
                    ("删除", DropStash),
                ],
                Field::Stashes,
                "没有储藏记录",
            ),
        };
        let filter = self.value(field, cx);
        let query = filter.trim();
        let mut tools = bar(38.).child(bold(title).mr(px(5.)).flex_none());
        for (i, (label, cmd)) in actions.into_iter().enumerate() {
            tools = tools.child(
                self.btn(
                    ("list-action", i),
                    label,
                    if i == 0 { Primary } else { Normal },
                    cmd,
                    cx,
                )
                .px(px(7.)),
            )
        }
        tools = tools
            .child(space())
            .child(icon(Icon::Search, 15., P::muted()))
            .child(div().w(px(174.)).min_w(px(92.)).child(self.field(field)));
        let mut base = fill_col().child(tools);
        let mut list = col()
            .flex_1()
            .id(("table", tab as usize))
            .overflow_y_scroll();
        let mut count = 0;
        let selected = &self.m.selected;
        match tab {
            TabKind::Branches => {
                base = base.child(headings(&[
                    ("名称", 215.),
                    ("上游跟踪", 145.),
                    ("状态", 80.),
                    ("最新提交", 0.),
                    ("更新时间", 115.),
                ]));
                for remote in [false, true] {
                    let items = r
                        .branches
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| {
                            b.is_remote == remote
                                && matches_filter(
                                    &format!("{} {}", b.display_name(), b.summary),
                                    query,
                                )
                        })
                        .collect::<Vec<_>>();
                    if items.is_empty() {
                        continue;
                    }
                    list = list.child(
                        header()
                            .child(if remote {
                                "远程分支"
                            } else {
                                "本地分支"
                            })
                            .child(items.len().to_string()),
                    );
                    for (i, b) in items {
                        count += 1;
                        let key = b.full_ref.clone();
                        let right_key = key.clone();
                        let first = row()
                            .w(px(215.))
                            .flex_none()
                            .gap(px(6.))
                            .when(remote, |d| d.child(icon(Icon::Cloud, 15., P::secondary())))
                            .when(!remote, |d| {
                                d.child(dot(
                                    if b.is_current {
                                        P::accent()
                                    } else {
                                        P::strong()
                                    },
                                    8.,
                                ))
                            })
                            .child(
                                text(b.display_name())
                                    .when(b.is_current, |d| d.font_weight(FontWeight::SEMIBOLD)),
                            )
                            .when(b.is_current, |d| {
                                d.child(pill("当前", P::soft(), P::accent()))
                            });
                        let item = selectable(selected.branch == key, 28.)
                            .child(first)
                            .child(
                                cell(b.upstream.clone().unwrap_or_else(|| "—".into()), 145.)
                                    .text_color(P::secondary()),
                            )
                            .child(tracking(b.ahead, b.behind).w(px(80.)).flex_none())
                            .child(text(b.summary.clone()).flex_1())
                            .child(
                                small(time_label(b.commit_time, &b.commit_date))
                                    .w(px(115.))
                                    .flex_none(),
                            )
                            .id(("branch", i))
                            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                                v.m.selected.branch = key.clone();
                                w.focus(&v.focus, cx);
                                if e.click_count() >= 2 {
                                    v.dispatch(Checkout, w, cx)
                                }
                                cx.notify()
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |v, e, w, cx| {
                                    v.m.selected.branch = right_key.clone();
                                    v.context(Menu::Branch, e, w, cx)
                                }),
                            );
                        list = list.child(item)
                    }
                }
            }
            TabKind::Tags => {
                base = base.child(headings(&[
                    ("标签名", 174.),
                    ("说明", 0.),
                    ("目标提交", 105.),
                    ("创建时间", 140.),
                    ("作者", 130.),
                ]));
                for (i, t) in r.tags.iter().enumerate() {
                    if !matches_filter(
                        &format!("{} {} {}", t.name, t.message, t.author_name),
                        query,
                    ) {
                        continue;
                    }
                    count += 1;
                    let name = t.name.clone();
                    let summary = if t.message.trim().is_empty() {
                        r.history
                            .commits
                            .iter()
                            .find(|c| c.id == t.target_id)
                            .map_or("—", |c| &c.summary)
                    } else {
                        t.message.as_str()
                    };
                    list = list.child(
                        selectable(selected.tag == name, 28.)
                            .child(
                                row()
                                    .w(px(174.))
                                    .gap(px(6.))
                                    .flex_none()
                                    .child(icon(Icon::Tag, 15., P::warning()))
                                    .child(bold(name.clone())),
                            )
                            .child(
                                text(summary.lines().next().unwrap_or_default().to_owned())
                                    .flex_1(),
                            )
                            .child(code(t.target_short.clone()).w(px(105.)).flex_none())
                            .child(small(t.date.clone()).w(px(140.)).flex_none())
                            .child(cell(t.author_name.clone(), 130.))
                            .id(("tag", i))
                            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                                v.m.selected.tag = name.clone();
                                w.focus(&v.focus, cx);
                                if e.click_count() >= 2 {
                                    v.dispatch(TagHistory, w, cx)
                                }
                                cx.notify()
                            })),
                    )
                }
            }
            TabKind::Remotes => {
                base = base.child(headings(&[
                    ("远程名", 130.),
                    ("获取地址", 0.),
                    ("推送地址", 0.),
                    ("操作", 134.),
                ]));
                for (i, r) in r.remotes.iter().enumerate() {
                    if !matches_filter(&format!("{} {} {}", r.name, r.fetch_url, r.push_url), query)
                    {
                        continue;
                    }
                    count += 1;
                    let name = r.name.clone();
                    let mut buttons = row().w(px(134.)).gap(px(3.)).flex_none();
                    for (j, (label, cmd)) in [
                        ("获取", Show(Dialog::Fetch)),
                        ("编辑", Show(Dialog::EditRemote)),
                        ("移除", RemoveRemote),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let remote = name.clone();
                        buttons = buttons.child(
                            button(
                                ("remote-op", i * 3 + j),
                                label,
                                Quiet,
                                self.m.busy.is_none(),
                                cx,
                                move |v, w, cx| {
                                    v.m.selected.remote = remote.clone();
                                    v.dispatch(cmd, w, cx)
                                },
                            )
                            .text_color(if j == 2 { P::error() } else { P::accent() })
                            .h(px(23.)),
                        )
                    }
                    list = list.child(
                        selectable(selected.remote == name, 28.)
                            .child(bold(name.clone()).w(px(130.)).flex_none())
                            .child(text(r.fetch_url.clone()).flex_1())
                            .child(
                                small(if r.fetch_url == r.push_url {
                                    "同获取地址".into()
                                } else {
                                    r.push_url.clone()
                                })
                                .flex_1(),
                            )
                            .child(buttons)
                            .id(("remote", i))
                            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                                v.m.selected.remote = name.clone();
                                w.focus(&v.focus, cx);
                                if e.click_count() >= 2 {
                                    v.dispatch(Show(Dialog::EditRemote), w, cx)
                                }
                                cx.notify()
                            })),
                    )
                }
            }
            _ => {
                base = base.child(headings(&[
                    ("储藏", 133.),
                    ("说明", 0.),
                    ("分支", 200.),
                    ("时间", 155.),
                ]));
                for (i, s) in r.stashes.iter().enumerate() {
                    if !matches_filter(&format!("{} {} {}", s.selector, s.message, s.branch), query)
                    {
                        continue;
                    }
                    count += 1;
                    let key = s.id.clone();
                    list = list.child(
                        selectable(selected.stash == key, 28.)
                            .child(
                                row().w(px(133.)).flex_none().child(
                                    pill(s.selector.clone(), P::soft(), P::accent())
                                        .font_family(crate::theme::mono()),
                                ),
                            )
                            .child(text(s.message.clone()).flex_1())
                            .child(cell(s.branch.clone(), 200.))
                            .child(small(s.date.clone()).w(px(155.)).flex_none())
                            .id(("stash", i))
                            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                                v.m.selected.stash = key.clone();
                                w.focus(&v.focus, cx);
                                if e.click_count() >= 2 {
                                    v.dispatch(Apply, w, cx)
                                }
                                cx.notify()
                            })),
                    )
                }
            }
        }
        if count == 0 {
            base.child(empty(if query.is_empty() {
                empty_text
            } else {
                "没有匹配的记录"
            }))
        } else {
            base.child(list)
        }
    }
}
