use crate::{
    app::AppView,
    icons::{icon, Icon},
    model::{branch_title, state_label, Command, Dialog, Menu, TABS},
    theme::{Palette as P, UI_FONT},
    widgets::{StyleKind::*, *},
};
use gpui::{prelude::*, *};
use rt_core::{RepoState, TabKind, APP_VERSION};

#[derive(Copy, Clone)]
pub enum Split {
    Sidebar,
    History,
    Detail,
}
pub struct Drag {
    split: Split,
    origin: Point<Pixels>,
    value: f32,
}
pub fn panel_height(w: &Window) -> f32 {
    (f32::from(w.viewport_size().height) - 188.).max(1.)
}
/// Pick the tabs that fit into `budget`; overflowing tabs collapse into a
/// "更多" button. The active tab is always kept visible.
pub fn visible_tabs(widths: &[f32], budget: f32, active_idx: usize) -> Vec<usize> {
    let total: f32 = widths.iter().sum();
    if total <= budget {
        return (0..widths.len()).collect();
    }
    const MORE_W: f32 = 70.;
    let mut sel: Vec<usize> = Vec::new();
    let mut used = 0.;
    for (i, width) in widths.iter().enumerate() {
        if used + width + MORE_W <= budget {
            sel.push(i);
            used += width;
        } else {
            break;
        }
    }
    if !sel.contains(&active_idx) && active_idx < widths.len() {
        sel.retain(|&i| i < active_idx);
        sel.push(active_idx);
        while sel.len() > 1 && sel.iter().map(|&i| widths[i]).sum::<f32>() + MORE_W > budget {
            if let Some(pos) = sel.iter().position(|&i| i != active_idx) {
                sel.remove(pos);
            } else {
                break;
            }
        }
    }
    sel
}
impl AppView {
    pub fn splitter(&self, split: Split, cx: &Context<Self>) -> Div {
        let horizontal = matches!(split, Split::History);
        div()
            .flex_none()
            .bg(P::border())
            .hover(|s| s.bg(P::accent()))
            .when(horizontal, |d| {
                d.w_full().h(px(4.)).cursor(CursorStyle::ResizeUpDown)
            })
            .when(!horizontal, |d| {
                d.h_full().w(px(4.)).cursor(CursorStyle::ResizeLeftRight)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    let ui = &v.m.config.ui;
                    let value = match split {
                        Split::Sidebar => ui.sidebar_width,
                        Split::History => ui.history_split,
                        Split::Detail => ui.details_width,
                    };
                    v.drag = Some(Drag {
                        split,
                        origin: e.position,
                        value,
                    });
                    cx.stop_propagation()
                }),
            )
    }
    fn drag(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.drag else { return };
        if !e.dragging() {
            self.drag = None;
            self.changed(cx);
            return;
        }
        let ui = &mut self.m.config.ui;
        let dx = f32::from(e.position.x - d.origin.x);
        match d.split {
            Split::Sidebar => ui.sidebar_width = (d.value + dx).clamp(200., 420.),
            Split::Detail => ui.details_width = (d.value + dx).clamp(260., 560.),
            Split::History => {
                ui.history_split = (d.value
                    + f32::from(e.position.y - d.origin.y) / panel_height(w))
                .clamp(0.30, 0.75)
            }
        }
        cx.notify()
    }
    fn end_drag(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            self.changed(cx)
        }
    }
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        use Command::*;
        let mut bar = bar(60.).px(px(12.)).gap(px(2.));
        if let Some(r) = &self.m.repo {
            bar = bar
                .child(
                    col()
                        .mr(px(10.))
                        .w(px(170.))
                        .overflow_hidden()
                        .child(bold(r.info.name.clone()))
                        .child(
                            row()
                                .gap(px(5.))
                                .child(icon(Icon::Branch, 13., P::secondary()))
                                .child(small(branch_title(&r.info))),
                        ),
                )
                .child(sep());
        }
        let items = [
            (Icon::Commit, "提交", Tab(TabKind::FileStatus)),
            (Icon::Pull, "拉取", Show(Dialog::Pull)),
            (Icon::Push, "推送", Show(Dialog::Push)),
            (Icon::Fetch, "获取", Show(Dialog::Fetch)),
            (Icon::Branch, "分支", Show(Dialog::Branch)),
            (Icon::Merge, "合并", Show(Dialog::Merge)),
            (Icon::Stash, "储藏", Show(Dialog::Stash)),
            (Icon::Tag, "标签", Show(Dialog::Tag)),
            (Icon::Terminal, "终端", Terminal),
            (Icon::Folder, "资源管理器", Explorer),
            (Icon::Refresh, "刷新", Refresh),
            (Icon::Settings, "设置", Show(Dialog::Settings)),
        ];
        for (i, (glyph, label, cmd)) in items.into_iter().enumerate() {
            if matches!(i, 1 | 4 | 8 | 10) {
                bar = bar.child(sep())
            }
            if i == 10 {
                bar = bar.child(space())
            }
            let enabled = self.enabled(cmd);
            let color = if i < 8 { P::accent() } else { P::secondary() };
            let base = col()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .h(px(52.))
                .w(px(if i == 9 { 70. } else { 58. }))
                .rounded(px(4.))
                .when(enabled, |d| {
                    d.hover(|s| s.bg(P::hover()).text_color(P::accent()))
                })
                .child(icon(glyph, 22., color))
                .child(text(label).line_height(px(16.)).text_size(px(11.5)));
            bar = bar.child(action(
                ("toolbar", i),
                base,
                enabled,
                cx,
                move |v, w, cx| v.dispatch(cmd, w, cx),
            ))
        }
        bar
    }
    fn tabs(&self, w: &Window, cx: &Context<Self>) -> Div {
        let active_tab = self.m.tab();
        let count = self.m.repo.as_ref().map_or(0, |r| r.status.change_count());
        let state = self.m.state();
        let open_tabs_menu = move |v: &mut AppView,
                                   e: &MouseDownEvent,
                                   w: &mut Window,
                                   cx: &mut Context<AppView>| {
            w.focus(&v.focus, cx);
            v.context(Menu::TabList, e, w, cx);
        };
        let mut bar = bar(34.).px_0().gap_0().bg(P::window());
        if !self.m.config.ui.show_sidebar {
            bar = bar.child(self.tool("expand", Icon::Expand, Command::Sidebar, cx))
        }
        let toggle = row()
            .id("tabs-toggle")
            .flex_none()
            .h_full()
            .w(px(28.))
            .justify_center()
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(P::secondary())
            .hover(|s| s.bg(P::hover()).text_color(P::accent()))
            .child(if self.tabs_collapsed { "»" } else { "«" })
            .on_click(cx.listener(|v, _, _, cx| {
                v.tabs_collapsed = !v.tabs_collapsed;
                v.m.menu = None;
                cx.notify();
            }));
        if self.tabs_collapsed {
            let title = TABS
                .iter()
                .find(|(tab, _)| *tab == active_tab)
                .map_or("历史", |(_, name)| *name);
            let selector = row()
                .id("tabs-select")
                .flex_none()
                .h_full()
                .justify_center()
                .px(px(12.))
                .gap(px(5.))
                .border_b_2()
                .border_color(P::accent())
                .bg(P::content())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(P::accent())
                .cursor_pointer()
                .hover(|s| s.bg(P::hover()))
                .child(text(title))
                .when(active_tab == TabKind::FileStatus && count > 0, |d| {
                    d.child(pill(count.to_string(), P::branch(), P::white()))
                })
                .child(text("▾").text_size(px(11.)).font_weight(FontWeight::NORMAL))
                .on_mouse_down(MouseButton::Left, cx.listener(open_tabs_menu));
            bar = bar.child(selector);
        } else {
            let widths: Vec<f32> = TABS
                .iter()
                .map(|(tab, title)| {
                    let chars = title.chars().count() as f32;
                    let badge = if *tab == TabKind::FileStatus && count > 0 {
                        26.
                    } else {
                        0.
                    };
                    24. + chars * 13. + badge
                })
                .collect();
            let avail = f32::from(w.viewport_size().width)
                - if self.m.config.ui.show_sidebar {
                    self.m.config.ui.sidebar_width + 4.
                } else {
                    0.
                };
            let reserve =
                36. + if !self.m.config.ui.show_sidebar {
                    30.
                } else {
                    0.
                } + if state != RepoState::Normal { 215. } else { 0. };
            let budget = (avail - reserve).max(130.);
            let active_idx = TABS
                .iter()
                .position(|(tab, _)| *tab == active_tab)
                .unwrap_or(0);
            let visible = visible_tabs(&widths, budget, active_idx);
            let hidden: Vec<usize> = (0..TABS.len()).filter(|i| !visible.contains(i)).collect();
            for i in visible {
                let (tab, title) = TABS[i];
                let active = active_tab == tab;
                let base = row()
                    .h_full()
                    .justify_center()
                    .px(px(12.))
                    .gap(px(4.))
                    .border_b_2()
                    .border_color(if active { P::accent() } else { P::window() })
                    .when(active, |d| {
                        d.bg(P::content())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(P::accent())
                    })
                    .when(!active, |d| {
                        d.text_color(P::secondary()).hover(|s| s.bg(P::toolbar()))
                    })
                    .child(text(title))
                    .when(tab == TabKind::FileStatus && count > 0, |d| {
                        d.child(pill(count.to_string(), P::branch(), P::white()))
                    });
                bar = bar.child(action(
                    ("tab", i),
                    base,
                    self.m.busy.is_none(),
                    cx,
                    move |v, _, cx| v.switch(tab, cx),
                ))
            }
            if !hidden.is_empty() {
                bar = bar.child(
                    row()
                        .id("tabs-more")
                        .flex_none()
                        .h_full()
                        .px(px(9.))
                        .gap(px(3.))
                        .cursor_pointer()
                        .text_color(P::secondary())
                        .text_size(px(12.))
                        .hover(|s| s.bg(P::hover()).text_color(P::accent()))
                        .child(text("更多"))
                        .child(text("▾").text_size(px(11.)))
                        .on_mouse_down(MouseButton::Left, cx.listener(open_tabs_menu)),
                );
            }
        }
        bar = bar.child(space());
        if state != RepoState::Normal {
            bar = bar
                .child(pill(state_label(state), P::tag(), P::tag_text()))
                .child(self.btn("continue", "继续", Link, Command::Continue, cx))
                .child(
                    self.btn("abort", "中止", Quiet, Command::Abort(state), cx)
                        .text_color(P::error()),
                );
        }
        bar.child(toggle)
    }
    fn body(&self, w: &Window, cx: &Context<Self>) -> Div {
        let ui = &self.m.config.ui;
        let mut body = row().flex_1().min_h_0().items_stretch().overflow_hidden();
        if ui.show_sidebar {
            body = body
                .child(self.sidebar(cx))
                .child(self.splitter(Split::Sidebar, cx))
        }
        let mut main = fill_col().bg(P::content());
        if let Some(repo) = &self.m.repo {
            main = main.child(self.tabs(w, cx)).child(match self.m.tab() {
                TabKind::History | TabKind::Search => self.history(w, cx),
                TabKind::FileStatus => self.changes(repo, w, cx),
                _ => self.lists(repo, cx),
            });
        } else {
            if !ui.show_sidebar {
                main = main.child(bar(34.).child(self.tool(
                    "expand-empty",
                    Icon::Expand,
                    Command::Sidebar,
                    cx,
                )))
            }
            main = main.child(self.welcome(cx))
        }
        body.child(main)
    }
    fn status(&self, cx: &Context<Self>) -> Div {
        let mut base = row()
            .flex_none()
            .h(px(24.))
            .border_t_1()
            .border_color(P::border())
            .bg(P::toolbar())
            .px(px(10.))
            .gap(px(10.))
            .text_color(P::secondary())
            .text_size(px(12.));
        if let Some(msg) = self.m.busy {
            base = base.child(text(msg).text_color(P::accent()))
        } else if self.m.search_pending {
            base = base.child(text("正在搜索…").text_color(P::accent()))
        }
        if let Some(r) = &self.m.repo {
            let info = &r.info;
            let count = r.status.change_count();
            base = base
                .child(icon(Icon::Branch, 14., P::secondary()))
                .child(bold(branch_title(info)).max_w(px(220.)))
                .when(info.upstream.is_some(), |d| {
                    d.child(tracking(info.ahead, info.behind))
                })
                .child(action(
                    "status-files",
                    row()
                        .gap(px(5.))
                        .flex_none()
                        .child(dot(
                            if count > 0 {
                                P::warning()
                            } else {
                                P::success()
                            },
                            7.,
                        ))
                        .child(text(format!("{count} 个未提交更改"))),
                    self.m.busy.is_none(),
                    cx,
                    |v, _, cx| v.switch(TabKind::FileStatus, cx),
                ))
                .when(info.state != RepoState::Normal, |d| {
                    d.child(text(state_label(info.state)).text_color(P::warning()))
                })
                .child(space())
                .child(small(info.path.to_string_lossy().into_owned()).max_w(relative(0.38)))
        } else {
            base = base.child(space())
        }
        base.child(small(format!("Git {}   ·   RuTree {APP_VERSION}", self.m.version)).flex_none())
    }
}
impl Render for AppView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        P::apply(self.m.config.ui.theme);
        if let Some(key) = self.next_focus.take() {
            self.focus_field(key, w, cx)
        }
        let mut root = col()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(P::window())
            .font_family(UI_FONT)
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(P::text())
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::keys))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::end_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_drag))
            .child(self.menubar(w, cx))
            .child(self.toolbar(cx))
            .child(self.body(w, cx))
            .child(self.status(cx));
        if let Some((menu, x, y)) = self.m.menu {
            root = root.child(self.popup(menu, x, y, w, cx))
        }
        if let Some(kind) = self.m.form.kind {
            root = root.child(self.dialog(kind, cx))
        }
        if let Some((msg, error, _)) = &self.m.toast {
            root = root.child(
                row()
                    .absolute()
                    .bottom(px(38.))
                    .left_0()
                    .w_full()
                    .justify_center()
                    .child(
                        row()
                            .gap(px(8.))
                            .max_w(px(770.))
                            .rounded(px(7.))
                            .px(px(15.))
                            .py(px(8.))
                            .bg(P::toast())
                            .shadow_md()
                            .text_color(P::white())
                            .child(dot(if *error { P::lane(1) } else { P::lane(2) }, 8.))
                            .child(div().min_w_0().child(compact_toast(msg))),
                    ),
            )
        }
        root
    }
}
fn compact_toast(s: &str) -> String {
    crate::model::compact(s, 144)
}
