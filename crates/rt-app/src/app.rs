use crate::{
    input::{TextInput, TextInputEvent},
    layout::Drag,
    model::*,
};
use gpui::{prelude::*, *};
use rt_core::TabKind;
use std::{collections::HashMap, time::Duration};

pub struct AppView {
    pub m: AppModel,
    pub fields: HashMap<Field, Entity<TextInput>>,
    pub focus: FocusHandle,
    pub next_focus: Option<Option<Field>>,
    pub drag: Option<Drag>,
    pub info_scroll: ScrollHandle,
    pub files_scroll: ScrollHandle,
    pub work_sort: u8,
    pub work_desc: bool,
    pub work_options_open: bool,
    pub branch_menu_open: bool,
    pub tabs_collapsed: bool,
}
impl AppView {
    pub fn new(m: AppModel, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |v, cx| {
                v.bounds(w);
                if v.m.busy.is_some() {
                    v.toast("操作进行中，请稍后关闭窗口", true, cx);
                    return false;
                }
                if let Err(e) = v.m.save() {
                    v.toast(e.to_string(), true, cx);
                }
                true
            })
            .unwrap_or(true)
        });
        cx.observe_window_bounds(w, |v, w, cx| {
            v.bounds(w);
            v.changed(cx);
            cx.notify()
        })
        .detach();
        let mut fields = HashMap::new();
        use Field::*;
        for (key, placeholder, h) in [
            (Quick, "搜索提交…", 24.),
            (Tree, "筛选书签或分支…", 28.),
            (Filter, "筛选提交…", 26.),
            (Title, "提交说明（必填）", 30.),
            (Body, "详细描述（可选）", 38.),
            (Search, "搜索标题、正文、作者或哈希…", 30.),
            (Branches, "筛选分支…", 26.),
            (Tags, "筛选标签…", 26.),
            (Remotes, "筛选远程…", 26.),
            (Stashes, "筛选储藏…", 26.),
            (WorkSearch, "搜索", 24.),
            (Form(0), "", 30.),
            (Form(1), "", 30.),
            (Form(2), "", 30.),
            (Form(3), "", 30.),
            (Form(4), "", 30.),
            (Form(5), "", 30.),
            (Form(6), "", 30.),
            (Form(7), "", 30.),
            (Form(8), "", 30.),
        ] {
            let entity = cx.new(|cx| {
                let mut input = TextInput::new(placeholder, "", false, cx);
                input.height = h;
                if matches!(key, Field::Title | Field::Body | Field::WorkSearch) {
                    input = input.frameless();
                }
                input
            });
            cx.subscribe_in(&entity, w, move |v, _, evt, w, cx| {
                v.input_event(key, evt, w, cx)
            })
            .detach();
            fields.insert(key, entity);
        }
        let mut view = Self {
            m,
            focus,
            fields,
            next_focus: None,
            drag: None,
            info_scroll: ScrollHandle::new(),
            files_scroll: ScrollHandle::new(),
            work_sort: 0,
            work_desc: false,
            work_options_open: false,
            branch_menu_open: false,
            tabs_collapsed: false,
        };
        view.startup(cx);
        // "跟随系统" theme: poll Windows' app theme registry value and repaint
        // when the OS switches between light and dark while RuTree is open.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(900))
                .await;
            let alive = this
                .update(cx, |v, cx| {
                    if v.m.config.ui.theme == rt_core::ThemeKind::System {
                        let before = crate::theme::Palette::is_dark();
                        crate::theme::Palette::apply(rt_core::ThemeKind::System);
                        if before != crate::theme::Palette::is_dark() {
                            cx.notify();
                        }
                    }
                })
                .is_ok();
            if !alive {
                break;
            }
        })
        .detach();
        view
    }
    pub fn bounds(&mut self, w: &Window) {
        let ui = &mut self.m.config.ui;
        match w.window_bounds() {
            WindowBounds::Windowed(b) if b.size.width >= px(1100.) && b.size.height >= px(680.) => {
                ui.window_width = b.size.width.into();
                ui.window_height = b.size.height.into();
                ui.window_x = b.origin.x.into();
                ui.window_y = b.origin.y.into();
                ui.window_maximized = false;
            }
            WindowBounds::Maximized(_) => ui.window_maximized = true,
            _ => {}
        }
    }
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        let id = self.m.ticket();
        self.m.save_request = id;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(410))
                .await;
            let _ = this.update(cx, |v, cx| {
                if id == v.m.save_request {
                    if let Err(err) = v.m.save() {
                        v.toast(format!("配置保存失败 {err}"), true, cx)
                    }
                }
            });
        })
        .detach()
    }
    pub fn toast(&mut self, msg: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        let id = self.m.ticket();
        self.m.toast = Some((short_error(&msg.into()), error, id));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(if error { 6000 } else { 3200 }))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.m.toast.as_ref().is_some_and(|t| t.2 == id) {
                    v.m.toast = None;
                    cx.notify()
                }
            });
        })
        .detach()
    }
    /// Every task inherits a repository generation. Per-panel tokens additionally
    /// invalidate responses arriving out of order inside one snapshot.
    pub fn background<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        receive: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let generation = self.m.generation;
        let job = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let value = job.await;
            let _ = this.update(cx, move |v, cx| {
                if generation == v.m.generation {
                    receive(v, value, cx);
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub fn field(&self, key: Field) -> Entity<TextInput> {
        self.fields[&key].clone()
    }
    pub fn value(&self, key: Field, cx: &App) -> String {
        self.field(key).read(cx).value(cx)
    }
    pub fn set(&self, key: Field, s: impl Into<String>, cx: &mut Context<Self>) {
        self.field(key).update(cx, |i, cx| i.set_value(s, cx))
    }
    pub fn focused(&self, w: &Window, cx: &App) -> Option<Field> {
        self.fields
            .iter()
            .find_map(|(k, e)| e.read(cx).focus_handle(cx).is_focused(w).then_some(*k))
    }
    pub fn focus_field(&self, key: Option<Field>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = key {
            w.focus(&self.field(key).read(cx).focus_handle(cx), cx)
        } else {
            w.focus(&self.focus, cx)
        }
    }
    pub fn active_field(&self) -> Field {
        if self.m.repo.is_none() {
            return if self.m.config.ui.show_sidebar {
                Field::Tree
            } else {
                Field::Quick
            };
        }
        match self.m.tab() {
            TabKind::History => Field::Filter,
            TabKind::Branches => Field::Branches,
            TabKind::Tags => Field::Tags,
            TabKind::Remotes => Field::Remotes,
            TabKind::Stashes => Field::Stashes,
            TabKind::Search => Field::Search,
            TabKind::FileStatus => Field::WorkSearch,
        }
    }
    fn input_event(
        &mut self,
        key: Field,
        evt: &TextInputEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evt {
            TextInputEvent::Changed(s) => {
                if let Field::Form(index) = key {
                    self.m.form.error.clear();
                    if self.m.form.kind == Some(Dialog::Clone) {
                        if index == 1 {
                            self.m.form.manual_dest = !s.is_empty()
                        }
                        if index == 0 && !self.m.form.manual_dest {
                            let dest = self.m.default_dir().join(clone_name(s));
                            self.field(Field::Form(1))
                                .update(cx, |i, cx| i.set_value_in(dest.to_string_lossy(), w, cx));
                        }
                    }
                } else if key == Field::Filter {
                    self.sync_filtered(cx)
                }
            }
            TextInputEvent::Submit(value) => {
                if self.m.form.kind.is_some() {
                    self.dispatch(Command::Submit, w, cx)
                } else if matches!(key, Field::Quick | Field::Search) && self.m.repo.is_some() {
                    if key == Field::Quick {
                        self.set(Field::Search, value, cx)
                    }
                    self.dispatch(Command::Search, w, cx);
                } else if key == Field::Title {
                    self.focus_field(Some(Field::Body), w, cx)
                }
            }
            TextInputEvent::Cancel => self.escape(w, cx),
        }
        cx.notify();
    }
    pub fn escape(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.branch_menu_open {
            self.branch_menu_open = false;
            cx.notify();
            return;
        }
        if self.work_options_open {
            self.work_options_open = false;
            cx.notify();
            return;
        }
        if self.m.form.dropdown {
            self.m.form.dropdown = false
        } else if self.m.form.kind.is_some() {
            if self.m.busy.is_none() {
                self.close_form()
            }
        } else if self.m.menu.take().is_none() {
            let key = self.focused(w, cx).unwrap_or_else(|| self.active_field());
            if !matches!(key, Field::Title | Field::Body) && !self.value(key, cx).is_empty() {
                self.field(key)
                    .update(cx, |i, cx| i.set_value_in("", w, cx));
                if key == Field::Filter {
                    self.sync_filtered(cx)
                }
                if key == Field::Search {
                    self.search(cx)
                }
            } else if self.m.tab() == TabKind::History
                && self.m.revision.is_some()
                && self.m.busy.is_none()
            {
                self.m.revision = None;
                self.refresh(false, cx)
            }
            w.focus(&self.focus, cx)
        }
        cx.notify()
    }
    pub fn keys(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let key = k.key.to_ascii_lowercase();
        let field = self.focused(w, cx);
        if field.is_some_and(|f| self.field(f).read(cx).composing()) {
            return;
        }
        let mods = k.modifiers;
        if key == "escape" {
            self.escape(w, cx)
        } else if self.m.form.kind.is_some() {
            if self.m.busy.is_some() { /* Suppress background input while a form is busy. */
            } else if key == "tab" {
                self.cycle_form(field, mods.shift, w, cx)
            } else if key == "enter" && field.is_none() {
                self.dispatch(Command::Submit, w, cx)
            } else {
                return;
            }
        } else if mods.control && !mods.alt && key == "f" {
            self.m.menu = None;
            self.focus_field(Some(self.active_field()), w, cx)
        } else if let Some(cmd) = shortcut(&key, mods.control && !mods.alt, mods.shift) {
            self.dispatch(cmd, w, cx)
        } else if field.is_none()
            && self.m.menu.is_none()
            && matches!(self.m.tab(), TabKind::History | TabKind::Search)
            && matches!(key.as_str(), "up" | "down")
        {
            self.move_commit(key == "down", cx)
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify()
    }
}
pub fn shortcut(key: &str, ctrl: bool, shift: bool) -> Option<Command> {
    use Command::*;
    if key == "f5" {
        return Some(Refresh);
    }
    if !ctrl {
        return None;
    }
    Some(match key {
        "o" if shift => Show(Dialog::Clone),
        "o" => Show(Dialog::Add),
        "n" => Show(Dialog::Init),
        "b" => Show(Dialog::Branch),
        "," | "comma" => Show(Dialog::Settings),
        "q" => Quit,
        "enter" => Commit,
        _ => Tab(TABS.get(key.parse::<usize>().ok()?.checked_sub(1)?)?.0),
    })
}
