#[cfg(not(target_os = "macos"))]
use crate::icons::{icon, Icon};
use crate::{
    app::AppView,
    icons::logo,
    model::{Command, Dialog, Menu, TABS},
    theme::Palette as P,
    widgets::*,
};
use gpui::{prelude::*, *};
use rt_core::{FileStatus, ThemeKind};

const TITLES: [&str; 3] = ["文件", "视图", "帮助"];
type Entry = (&'static str, &'static str, Command);
const RULE: Entry = ("", "", Command::Close);
impl AppView {
    pub fn menubar(&self, w: &Window, cx: &Context<Self>) -> Div {
        // macOS keeps the native traffic lights on the left of the same 32px
        // bar, so reserve room for them and leave window buttons to AppKit.
        let brand_width = if cfg!(target_os = "macos") { 166. } else { 92. };
        let mut brand = row()
            .h_full()
            .w(px(brand_width))
            .gap(px(6.))
            .flex_none()
            .child(logo(18.))
            .child(bold("RuTree"));
        #[cfg(not(target_os = "macos"))]
        {
            brand = brand
                .pl(px(10.))
                .window_control_area(WindowControlArea::Drag);
        }
        #[cfg(target_os = "macos")]
        {
            brand = brand
                .pl(px(76.))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move());
        }
        let mut bar = row()
            .flex_none()
            .h(px(32.))
            .w_full()
            .gap_0()
            .bg(P::window())
            .border_b_1()
            .border_color(P::border())
            .child(brand);
        for (i, title) in TITLES.iter().copied().enumerate() {
            let active = self.m.menu.is_some_and(|m| m.0 == Menu::Main(i));
            let menu_x = brand_width + 51. * i as f32;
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
                    v.m.menu = (!active).then_some((Menu::Main(i), menu_x, 31.))
                },
            ))
        }
        // Empty title bar area: drag the window.
        let mut drag = div().flex_1().h_full().min_w(px(40.));
        #[cfg(not(target_os = "macos"))]
        {
            drag = drag.window_control_area(WindowControlArea::Drag);
        }
        #[cfg(target_os = "macos")]
        {
            drag = drag.on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move());
        }
        bar = bar.child(drag);
        // Windows caption buttons: GPUI's WindowControlArea hitboxes let
        // Windows handle minimize, maximize/restore and close (including the
        // close guard) natively. macOS uses the native traffic lights instead.
        #[cfg(not(target_os = "macos"))]
        {
            let maximized = matches!(w.window_bounds(), WindowBounds::Maximized(_));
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
        let new_branch = ("新建分支…", "Ctrl+B", Show(Dialog::Branch));
        let merge = ("合并到当前分支…", "", Show(Dialog::Merge));
        let rename = ("重命名选中分支…", "", Show(Dialog::Rename));
        let del = ("删除选中分支", "", DeleteBranch);
        let tag = ("新建标签…", "", Show(Dialog::Tag));
        let copy = ("复制当前提交哈希", "", CopyId);
        let path = ("复制选中文件路径", "", CopyPath);
        let reset = ("重置到选中提交…", "", Show(Dialog::Reset));
        match menu {
            // The main menu only keeps actions without a control in the
            // toolbar, tabs, detail panes or context menus below. Everything
            // else (fetch/pull/push, branches, tags, remotes, stashes,
            // terminal, explorer, refresh, settings, copy, reset, wrap ...)
            // lives in the surface below, so the menu bar stays at 3 menus.
            Menu::Main(0) => vec![
                ("添加仓库…", "Ctrl+O", Show(Dialog::Add)),
                ("克隆仓库…", "Ctrl+Shift+O", Show(Dialog::Clone)),
                ("新建仓库…", "Ctrl+N", Show(Dialog::Init)),
                RULE,
                ("退出", "Ctrl+Q", Quit),
            ],
            Menu::Main(1) => vec![
                ("显示侧边栏", "", Sidebar),
                ("显示提交图", "", Graph),
                RULE,
                ("浅色主题", "", Theme(ThemeKind::Light)),
                ("深色主题", "", Theme(ThemeKind::Dark)),
                ("跟随系统", "", Theme(ThemeKind::System)),
                RULE,
                ("重置布局", "", Layout),
            ],
            Menu::Main(_) => vec![
                ("关于 RuTree", "", Show(Dialog::About)),
                ("快捷键一览", "", Show(Dialog::Shortcuts)),
            ],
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

#[cfg(test)]
mod tests {
    #[test]
    fn menubar_is_merged_to_three_menus() {
        assert_eq!(super::TITLES, ["文件", "视图", "帮助"]);
    }
}
