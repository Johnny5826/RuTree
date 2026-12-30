use crate::{
    app::AppView,
    icons::{icon, logo, Icon},
    model::{Command, Dialog, Menu, TABS},
    theme::Palette as P,
    widgets::*,
};
use gpui::{prelude::*, *};
use rt_core::{FileStatus, RepoState, ThemeKind};

const TITLES: [&str; 10] = [
    "文件", "编辑", "视图", "仓库", "分支", "标签", "远程", "工具", "窗口", "帮助",
];
type Entry = (&'static str, &'static str, Command);
const RULE: Entry = ("", "", Command::Close);
impl AppView {
    pub fn menubar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let maximized = matches!(w.window_bounds(), WindowBounds::Maximized(_));
        let mut bar = row()
            .flex_none()
            .h(px(32.))
            .w_full()
            .gap_0()
            .bg(P::window())
            .border_b_1()
            .border_color(P::border())
            .child(
                row()
                    .h_full()
                    .w(px(92.))
                    .pl(px(10.))
                    .gap(px(6.))
                    .flex_none()
                    .window_control_area(WindowControlArea::Drag)
                    .child(logo(18.))
                    .child(bold("RuTree")),
            );
        for (i, title) in TITLES.iter().copied().enumerate() {
            let active = self.m.menu.is_some_and(|m| m.0 == Menu::Main(i));
            bar = bar.child(action(
                ("menu", i),
                row()
                    .h(px(26.))
                    .w(px(51.))
                    .justify_center()
                    .rounded(px(3.))
                    .when(active, |d| d.bg(P::selection()))
                    .hover(|s| s.bg(P::hover()))
                    .child(text(title)),
                true,
                cx,
                move |v, w, cx| {
                    w.focus(&v.focus, cx);
                    v.m.menu = (!active).then_some((Menu::Main(i), 92. + 51. * i as f32, 31.))
                },
            ))
        }
        // Empty title bar area: OS caption drag (moving + double-click maximize/restore).
        bar = bar.child(
            div()
                .flex_1()
                .h_full()
                .min_w(px(40.))
                .window_control_area(WindowControlArea::Drag),
        );
        // Caption buttons: GPUI's WindowControlArea hitboxes let Windows handle
        // minimize, maximize/restore and close (including the close guard) natively.
        let controls = [
            (WindowControlArea::Min, Icon::Minimize, "win-min-btn", false),
            (
                WindowControlArea::Max,
                if maximized {
                    Icon::Restore
                } else {
                    Icon::Maximize
                },
                "win-max-btn",
                false,
            ),
            (WindowControlArea::Close, Icon::Close, "win-close-btn", true),
        ];
        for (i, (area, glyph, group, close)) in controls.into_iter().enumerate() {
            let mut button = div()
                .id(("winctl", i))
                .group(group)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(46.))
                .window_control_area(area);
            button = if close {
                button.hover(|s| s.bg(rgb(0xe81123))).child(
                    icon(glyph, 13., P::secondary())
                        .group_hover(group, |s| s.text_color(P::white())),
                )
            } else {
                button.hover(|s| s.bg(P::selection())).child(
                    icon(glyph, 13., P::secondary())
                        .group_hover(group, |s| s.text_color(P::text())),
                )
            };
            bar = bar.child(button)
        }
        bar
    }
    pub fn context(
        &mut self,
        menu: Menu,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.focus(&self.focus, cx);
        self.m.menu = Some((menu, e.position.x.into(), e.position.y.into()));
        cx.stop_propagation();
        cx.notify()
    }
    fn entries(&self, menu: Menu) -> Vec<Entry> {
        use Command::*;
        let settings = ("设置…", "Ctrl+,", Show(Dialog::Settings));
        let about = ("关于 RuTree", "", Show(Dialog::About));
        let keys = ("快捷键一览", "", Show(Dialog::Shortcuts));
        let new_branch = ("新建分支…", "Ctrl+B", Show(Dialog::Branch));
        let merge = ("合并到当前分支…", "", Show(Dialog::Merge));
        let rename = ("重命名选中分支…", "", Show(Dialog::Rename));
        let del = ("删除选中分支", "", DeleteBranch);
        let tag = ("新建标签…", "", Show(Dialog::Tag));
        let copy = ("复制当前提交哈希", "", CopyId);
        let path = ("复制选中文件路径", "", CopyPath);
        let reset = ("重置到选中提交…", "", Show(Dialog::Reset));
        let refresh = ("刷新", "F5", Refresh);
        let terminal = ("打开终端", "", Terminal);
        let explorer = ("在资源管理器中显示", "", Explorer);
        match menu {
            Menu::Main(0) => vec![
                ("添加仓库…", "Ctrl+O", Show(Dialog::Add)),
                ("克隆仓库…", "Ctrl+Shift+O", Show(Dialog::Clone)),
                ("新建仓库…", "Ctrl+N", Show(Dialog::Init)),
                RULE,
                refresh,
                settings,
                RULE,
                ("退出", "Ctrl+Q", Quit),
            ],
            Menu::Main(1) => vec![copy, path],
            Menu::Main(2) => {
                let mut items = vec![
                    ("显示侧边栏", "", Sidebar),
                    ("显示提交图", "", Graph),
                    ("Diff 自动换行", "", Wrap),
                    RULE,
                    ("浅色主题", "", Theme(ThemeKind::Light)),
                    ("深色主题", "", Theme(ThemeKind::Dark)),
                    ("跟随系统", "", Theme(ThemeKind::System)),
                    RULE,
                ];
                let keys = [
                    "Ctrl+1", "Ctrl+2", "Ctrl+3", "Ctrl+4", "Ctrl+5", "Ctrl+6", "Ctrl+7",
                ];
                items.extend(
                    TABS.into_iter()
                        .zip(keys)
                        .map(|((t, name), key)| (name, key, Tab(t))),
                );
                items
            }
            Menu::Main(3) => vec![
                refresh,
                explorer,
                terminal,
                RULE,
                ("储藏更改…", "", Show(Dialog::Stash)),
                reset,
                RULE,
                ("继续当前操作", "", Continue),
                ("中止合并", "", Abort(RepoState::Merging)),
                ("中止变基", "", Abort(RepoState::Rebasing)),
                ("中止拣选", "", Abort(RepoState::CherryPicking)),
            ],
            Menu::Main(4) => vec![
                new_branch,
                merge,
                ("变基…", "", Show(Dialog::Rebase)),
                RULE,
                del,
                rename,
            ],
            Menu::Main(5) => vec![tag, ("删除选中标签…", "", DeleteTag)],
            Menu::Main(6) => vec![
                ("获取…", "", Show(Dialog::Fetch)),
                ("拉取…", "", Show(Dialog::Pull)),
                ("推送…", "", Show(Dialog::Push)),
                RULE,
                ("添加远程…", "", Show(Dialog::AddRemote)),
            ],
            Menu::Main(7) => vec![terminal, explorer, RULE, settings, about, keys],
            Menu::Main(8) => vec![
                ("最小化", "", Minimize),
                ("关闭窗口", "Ctrl+Q", Quit),
                RULE,
                ("重置布局", "", Layout),
            ],
            Menu::Main(_) => vec![about, keys],
            Menu::TabList => TABS
                .iter()
                .map(|(tab, name)| (*name, "", Tab(*tab)))
                .collect(),
            Menu::Bookmark(_) => vec![
                ("打开", "", OpenBookmark),
                ("在资源管理器中显示", "", RevealBookmark),
                RULE,
                ("从书签移除", "", Forget),
            ],
            Menu::Commit => vec![copy, RULE, new_branch, tag, ("拣选", "", Pick), reset],
            Menu::Branch => vec![
                ("检出", "", Checkout),
                merge,
                rename,
                del,
                RULE,
                ("复制名称", "", CopyBranch),
            ],
            Menu::Work => {
                let (stage, discard) = match self.m.working.file.as_ref() {
                    Some(f) if f.staged => ("取消暂存", None),
                    Some(f) if f.status == FileStatus::Untracked => {
                        ("暂存", Some("删除未跟踪文件…"))
                    }
                    Some(f) if f.status == FileStatus::Conflicted => ("标记为已解决", None),
                    _ => ("暂存", Some("丢弃更改…")),
                };
                let mut items = vec![(stage, "", Stage)];
                if let Some(label) = discard {
                    items.push((label, "", Discard))
                }
                items.extend([RULE, path]);
                items
            }
        }
    }
    pub fn popup(&self, menu: Menu, x: f32, y: f32, w: &Window, cx: &Context<Self>) -> Div {
        let entries = self.entries(menu);
        let height = 10.
            + entries
                .iter()
                .map(|e| if e.0.is_empty() { 9. } else { 28. })
                .sum::<f32>();
        let x = x.min(f32::from(w.viewport_size().width) - 240.).max(2.);
        let y = y
            .min(f32::from(w.viewport_size().height) - height - 4.)
            .max(2.);
        let ui = &self.m.config.ui;
        let mut list = col()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(236.))
            .p(px(4.))
            .rounded(px(4.))
            .border_1()
            .border_color(P::border())
            .bg(P::content())
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (i, (label, key, cmd)) in entries.into_iter().enumerate() {
            if label.is_empty() {
                list = list.child(div().my(px(4.)).child(line()));
                continue;
            }
            let checked = match cmd {
                Command::Theme(t) => ui.theme == t,
                Command::Sidebar => ui.show_sidebar,
                Command::Graph => ui.show_graph,
                Command::Wrap => ui.diff_wrap,
                Command::Tab(t) => ui.active_tab == t && self.m.repo.is_some(),
                _ => false,
            };
            let enabled = self.enabled(cmd);
            let base = row()
                .h(px(28.))
                .px(px(6.))
                .rounded(px(3.))
                .when(enabled, |d| {
                    d.hover(|s| s.bg(P::accent()).text_color(P::white()))
                })
                .child(div().w(px(18.)).when(checked, |d| d.child("✓")))
                .child(text(label))
                .child(space())
                .child(text(key).text_size(px(11.5)));
            list = list.child(action(
                ("dropdown", i),
                base,
                enabled,
                cx,
                move |v, w, cx| v.dispatch(cmd, w, cx),
            ))
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.m.menu = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| {
                    v.m.menu = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(list)
    }
}
