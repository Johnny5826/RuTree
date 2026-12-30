use crate::{
    engine::{self, Report},
    integration,
    options::{default_dir, normalize, Options, PRODUCT, VERSION},
};
use gpui::{
    div, img, prelude::*, px, relative, rgb, App, Bounds, Context, Div, Entity, FocusHandle,
    FontWeight, KeyDownEvent, RenderImage, Rgba, SharedString, Stateful, TitlebarOptions, Window,
    WindowBounds, WindowOptions,
};
use rt_ui_kit::{render_image, Palette, TextInput, TextInputEvent, UI_FONT};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{mpsc, Arc},
    time::Duration,
};

const LOGO: &[u8] = include_bytes!("../../../assets/images/logo.png");

pub fn run(options: Options, dir: String) -> Result<(), String> {
    let title = if options.uninstall {
        "RuTree 卸载"
    } else {
        "RuTree 安装向导"
    };
    let logo = render_image(
        image::load_from_memory(LOGO)
            .map_err(|e| e.to_string())?
            .into_rgba8(),
    );
    let error = Rc::new(Cell::new(None));
    let startup_error = error.clone();
    gpui_platform::application().run(move |cx| {
        rt_ui_kit::init(cx, None);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, gpui::size(px(610.), px(440.)), cx);
        let settings = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            is_resizable: false,
            ..Default::default()
        };
        let opening = cx.open_window(settings, move |window, cx| {
            cx.new(|cx| WizardApp::new(options, dir, logo, window, cx))
        });
        cx.spawn(async move |cx| match opening.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(e) => {
                startup_error.set(Some(e.to_string()));
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    error.take().map_or(Ok(()), Err)
}

enum Event {
    Progress(f32, String),
    Finished(Result<Report, String>),
}

enum Page {
    Options,
    Working(f32, String),
    Done(Report),
    Failed(String),
}

impl Page {
    fn prepare_close(
        &mut self,
        options: &mut Options,
        launch: impl FnOnce() -> std::io::Result<()>,
    ) -> bool {
        let Self::Done(report) = self else {
            return !matches!(self, Self::Working(..));
        };
        // The engine already scheduled removal of a running uninstaller.
        // Consume the checkbox before spawning so a second close cannot launch twice.
        if !options.uninstall && std::mem::take(&mut options.run) {
            if let Err(e) = launch() {
                report
                    .warnings
                    .push(format!("启动失败，请手动打开应用。{e}"));
                return false;
            }
        }
        true
    }
}

struct WizardApp {
    options: Options,
    dir: String,
    input: Entity<TextInput>,
    picking_folder: bool,
    focus: FocusHandle,
    logo: Arc<RenderImage>,
    page: Page,
    detected: Option<String>,
}

// Keep the entered environment variable on the result page only if it still
// resolves to the verified directory. The tooltip shows the full path.
fn directory_label<'a>(entered: &'a str, resolved: &'a str) -> &'a str {
    if entered.contains('%') && normalize(entered).as_deref() == Ok(resolved) {
        entered
    } else {
        resolved
    }
}

fn start_dir(current: &str, default: &Path) -> PathBuf {
    // Expand valid inputs such as %LOCALAPPDATA%\Programs without changing the text box.
    let normalized = normalize(current);
    let path = Path::new(normalized.as_deref().unwrap_or(current));
    if let Some(dir) = path
        .ancestors()
        .find(|dir| !dir.as_os_str().is_empty() && dir.is_dir())
    {
        return dir.to_path_buf();
    }
    if default.is_dir() {
        return default.to_path_buf();
    }
    std::env::home_dir()
        .filter(|home| home.is_dir())
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn label(text: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .flex_none()
        .text_size(px(size))
        .line_height(px(size + 7.))
        .text_color(color)
        .child(text.into())
}

fn separator() -> Div {
    div()
        .flex_none()
        .w_full()
        .h(px(1.))
        .my(px(4.))
        .bg(rgb(0xe3e6ea))
}

enum Button {
    Primary,
    Danger,
    Secondary,
}

fn button(
    title: &'static str,
    width: f32,
    style: Button,
    enabled: bool,
    click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let secondary = matches!(style, Button::Secondary);
    let (bg, hover, pressed) = match style {
        Button::Primary => (Palette::accent(), rgb(0x1668c4), rgb(0x1259ab)),
        Button::Danger => (Palette::error(), rgb(0xa93226), rgb(0x90291f)),
        Button::Secondary => (Palette::content(), Palette::hover(), Palette::selection()),
    };
    div()
        .id(title)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(35.))
        .rounded(px(5.))
        .border_1()
        .border_color(if secondary { Palette::border() } else { bg })
        .bg(bg)
        .text_color(if secondary {
            Palette::text()
        } else {
            Palette::content()
        })
        .child(title)
        .when(!enabled, |el| el.opacity(0.45))
        .when(enabled, |el| {
            el.focusable()
                .tab_stop(true)
                .cursor_pointer()
                .hover(|s| s.bg(hover))
                .active(|s| s.bg(pressed))
                .focus_visible(|s| s.border_color(rgb(0x14539e)))
                .on_click(click)
        })
}

impl WizardApp {
    fn new(
        options: Options,
        dir: String,
        logo: Arc<RenderImage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let input = cx.new(|cx| TextInput::new("请选择或输入安装目录", dir.clone(), false, cx));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if !matches!(this.page, Page::Options) {
                return;
            }
            match event {
                TextInputEvent::Changed(text) => {
                    this.dir.clone_from(text);
                    cx.notify();
                }
                TextInputEvent::Submit(_) => this.start(window, cx),
                TextInputEvent::Cancel => this.finish(window, cx),
            }
        })
        .detach();
        let wizard = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            wizard.update(cx, Self::should_close).unwrap_or(true)
        });
        let detected = if options.uninstall {
            None
        } else {
            integration::detected_install()
        };
        Self {
            options,
            dir,
            input,
            picking_folder: false,
            focus,
            logo,
            page: Page::Options,
            detected,
        }
    }

    fn upgrades_existing(&self) -> bool {
        self.detected.as_deref().is_some_and(|detected| {
            normalize(&self.dir).is_ok_and(|current| current.eq_ignore_ascii_case(detected))
        })
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking_folder || !matches!(self.page, Page::Options) {
            return;
        }
        // The synchronous Windows dialog pumps messages while GPUI still holds
        // the App borrow. Let rfd run its modal loop on a separate thread.
        self.picking_folder = true;
        let picker = rfd::AsyncFileDialog::new()
            .set_parent(window)
            .set_title("选择安装目录")
            .set_directory(start_dir(&self.dir, Path::new(&default_dir())))
            .pick_folder();
        cx.spawn(async move |wizard, cx| {
            let selected = picker.await;
            let _ = wizard.update(cx, |this, cx| {
                this.picking_folder = false;
                if let Some(folder) = selected {
                    this.dir = folder.path().to_string_lossy().into_owned();
                    this.input
                        .update(cx, |input, cx| input.set_value(this.dir.clone(), cx));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking_folder || !matches!(self.page, Page::Options) {
            return;
        }
        let Ok(dir) = normalize(&self.dir) else {
            return;
        };
        self.dir.clone_from(&dir);
        window.focus(&self.focus, cx);
        self.page = Page::Working(0., "检查安装目录与文件清单".into());
        cx.notify();

        let options = self.options.clone();
        let (tx, rx) = mpsc::channel();
        cx.background_executor()
            .spawn(async move {
                let result = engine::execute(&options, &dir, |fraction, name| {
                    let _ = tx.send(Event::Progress(fraction, name.into()));
                });
                let _ = tx.send(Event::Finished(result));
            })
            .detach();

        // Drain a burst of small files in a single UI update. No timer runs on idle pages.
        cx.spawn(async move |wizard, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(33))
                .await;
            let mut next = None;
            loop {
                match rx.try_recv() {
                    Ok(Event::Progress(f, file)) => next = Some(Page::Working(f, file)),
                    Ok(Event::Finished(result)) => {
                        next = Some(match result {
                            Ok(report) => Page::Done(report),
                            Err(error) => Page::Failed(error),
                        });
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        next = Some(Page::Failed("后台任务中断，请重试。".into()));
                        break;
                    }
                }
            }
            if let Some(page) = next {
                let finished = !matches!(page, Page::Working(..));
                let updated = wizard.update(cx, |wizard, cx| {
                    wizard.page = page;
                    cx.notify();
                });
                if finished || updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn should_close(&mut self, cx: &mut Context<Self>) -> bool {
        let ready = self.page.prepare_close(&mut self.options, || {
            integration::launch(Path::new(&self.dir))
        });
        if !ready && matches!(self.page, Page::Done(_)) {
            cx.notify();
        }
        ready
    }

    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(cx) {
            window.remove_window();
        }
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(self.dir.clone(), cx));
        self.page = Page::Options;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking_folder || matches!(self.page, Page::Working(..)) {
            return;
        }
        match event.keystroke.key.as_str() {
            "tab" => {
                if event.keystroke.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                cx.stop_propagation();
            }
            "escape" => self.finish(window, cx),
            // Focused controls handle their own Enter, including IME composition.
            "enter" if self.focus.is_focused(window) && !event.is_held => match self.page {
                Page::Options => self.start(window, cx),
                Page::Done(_) => self.finish(window, cx),
                Page::Failed(_) => self.back(window, cx),
                Page::Working(..) => {}
            },
            _ => {}
        }
    }

    fn header(&self) -> Div {
        let verb = if self.options.uninstall {
            "卸载"
        } else {
            "安装"
        };
        let (title, hint, color) = match &self.page {
            Page::Options if self.options.uninstall => (
                format!("卸载 {PRODUCT} {VERSION}"),
                "请确认要移除的程序和用户数据范围。",
                Palette::text(),
            ),
            Page::Options => (
                format!("安装 {PRODUCT} {VERSION}"),
                "RuTree Git 图形客户端，支持提交图、暂存提交、分支合并与远程同步。",
                Palette::text(),
            ),
            Page::Working(..) => (
                format!("正在{verb} {PRODUCT}"),
                "请稍候，操作完成后会自动显示结果。",
                Palette::text(),
            ),
            Page::Done(_) => (
                if self.options.uninstall {
                    "卸载成功".into()
                } else {
                    format!("{PRODUCT} 安装成功")
                },
                "操作已完成，可以关闭向导。",
                Palette::success(),
            ),
            Page::Failed(_) => (
                format!("{verb}失败"),
                "请检查下方的错误信息，返回后可重试。",
                Palette::error(),
            ),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(90.))
            .px(px(25.))
            .gap(px(17.))
            .child(img(self.logo.clone()).size(px(50.)).flex_none())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .flex_1()
                    .min_w_0()
                    .child(label(title, 23., color).font_weight(FontWeight::SEMIBOLD))
                    .child(label(hint, 13., rgb(0x56667a))),
            )
    }

    fn checkbox(
        &self,
        text: &'static str,
        field: fn(&mut Options) -> &mut bool,
        checked: bool,
        color: Rgba,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(text)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(26.))
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .rounded(px(3.))
            .hover(|s| s.bg(rgb(0xf2f7fc)))
            .active(|s| s.bg(Palette::selection()))
            .focus_visible(|s| s.bg(Palette::accent_light()))
            .on_click(cx.listener(move |this, _, _, cx| {
                let value = field(&mut this.options);
                *value = !*value;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(17.))
                    .rounded(px(3.))
                    .border_1()
                    .when(checked, |el| {
                        el.bg(Palette::accent())
                            .border_color(Palette::accent())
                            .font_family("Segoe UI Symbol")
                            .font_weight(FontWeight::BOLD)
                            .text_color(Palette::content())
                            .text_size(px(13.))
                            .line_height(px(15.))
                            .child("✓")
                    })
                    .when(!checked, |el| {
                        el.bg(Palette::content()).border_color(rgb(0x949fac))
                    }),
            )
            .child(label(text, 15., color))
    }

    fn directory(&self, cx: &Context<Self>) -> Div {
        let entered = self.input.read(cx).value(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(5.))
            .child(label("安装目录", 15., Palette::text()).font_weight(FontWeight::SEMIBOLD))
            .child(
                div()
                    .id("path")
                    .w_full()
                    .truncate()
                    .text_ellipsis_middle()
                    .text_color(Palette::accent())
                    .child(directory_label(&entered, &self.dir).to_owned())
                    .tooltip({
                        let path = self.dir.clone();
                        move |_, cx| cx.new(|_| PathTip(path.clone())).into()
                    }),
            )
    }

    fn install(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.))
            .child(label("安装目录", 15., Palette::text()).font_weight(FontWeight::SEMIBOLD))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().child(self.input.clone()))
                    .child(
                        button(
                            "选择路径",
                            98.,
                            Button::Secondary,
                            !self.picking_folder,
                            cx.listener(|this, _, window, cx| this.browse(window, cx)),
                        )
                        .h(px(30.)),
                    ),
            )
            .when(self.upgrades_existing(), |el| {
                el.child(label(
                    "检测到已安装的 RuTree，将覆盖更新到此目录（书签、配置和用户数据保留）。",
                    13.,
                    Palette::accent(),
                ))
            })
            .child(separator())
            .child(self.checkbox(
                "创建桌面快捷方式",
                |o| &mut o.desktop,
                self.options.desktop,
                Palette::text(),
                cx,
            ))
            .child(self.checkbox(
                "创建开始菜单快捷方式",
                |o| &mut o.start_menu,
                self.options.start_menu,
                Palette::text(),
                cx,
            ))
            .child(self.checkbox(
                "安装完成后运行 RuTree",
                |o| &mut o.run,
                self.options.run,
                Palette::text(),
                cx,
            ))
    }

    fn uninstall(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.))
            .child(self.directory(cx))
            .child(separator())
            .child("将删除客户端、随附资源、快捷方式和 Windows 卸载入口。")
            .child(label(
                "默认保留用户数据（书签、配置和窗口偏好）和自行添加的其他文件。",
                14.,
                rgb(0x56667a),
            ))
            .child(
                self.checkbox(
                    "同时删除用户数据（书签、配置与窗口偏好）",
                    |o| &mut o.purge_data,
                    self.options.purge_data,
                    Palette::error(),
                    cx,
                )
                .mt(px(5.)),
            )
            .when(self.options.purge_data, |el| {
                el.child(label(
                    "此操作无法撤销，请确认已备份需要保留的数据。",
                    14.,
                    Palette::error(),
                ))
            })
    }

    fn progress(fraction: f32, file: &str) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .justify_center()
            .size_full()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        label("当前进度", 16., Palette::text()).font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(label(
                        format!("{:.0}%", fraction * 100.),
                        15.,
                        Palette::accent(),
                    )),
            )
            .child(
                div()
                    .w_full()
                    .h(px(14.))
                    .rounded(px(7.))
                    .bg(rgb(0xe6edf6))
                    .overflow_hidden()
                    .child(div().h_full().w(relative(fraction)).bg(Palette::accent())),
            )
            .child(
                label(file.to_owned(), 14., rgb(0x56667a))
                    .truncate()
                    .text_ellipsis_middle(),
            )
    }

    fn done(&self, report: &Report, cx: &Context<Self>) -> Div {
        let body = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(9.))
            .child(self.directory(cx))
            .child(separator());
        let body = if self.options.uninstall {
            body.child(if self.options.purge_data {
                "用户数据已清理。"
            } else {
                "已保留书签、配置和窗口偏好。"
            })
            .when(report.deferred, |el| {
                el.child("退出向导后将在后台清理卸载程序和空目录。")
            })
        } else {
            let shortcuts = match report.links.len() {
                2 => "已创建桌面和开始菜单快捷方式。",
                1 if self.options.desktop && !self.options.start_menu => "已创建桌面快捷方式。",
                1 if !self.options.desktop => "已创建开始菜单快捷方式。",
                1 => "已创建一个快捷方式。",
                _ => "未创建快捷方式。",
            };
            body.child(shortcuts)
                .child(label(
                    "可在 Windows 设置的「已安装的应用」中卸载。",
                    14.,
                    rgb(0x56667a),
                ))
                .child(
                    self.checkbox(
                        "运行 RuTree",
                        |o| &mut o.run,
                        self.options.run,
                        Palette::text(),
                        cx,
                    )
                    .mt(px(5.)),
                )
        };
        body.children(
            report
                .warnings
                .iter()
                .map(|w| label(w.clone(), 14., Palette::error())),
        )
    }

    fn footer(&self, valid: bool, cx: &Context<Self>) -> Div {
        let row = div()
            .flex()
            .flex_none()
            .h(px(68.))
            .px(px(24.))
            .items_center()
            .justify_end()
            .gap(px(10.));
        match self.page {
            Page::Options => {
                let (text, style) = if self.options.uninstall {
                    ("卸载", Button::Danger)
                } else {
                    ("开始安装", Button::Primary)
                };
                row.child(
                    div()
                        .flex_1()
                        .child(label("仅当前 Windows 用户", 13., rgb(0x56667a))),
                )
                .child(button(
                    text,
                    108.,
                    style,
                    valid,
                    cx.listener(|this, _, window, cx| this.start(window, cx)),
                ))
                .child(button(
                    "取消",
                    84.,
                    Button::Secondary,
                    true,
                    cx.listener(|this, _, window, cx| this.finish(window, cx)),
                ))
            }
            Page::Working(..) => row.child(label("正在处理，请勿关闭窗口", 14., rgb(0x56667a))),
            Page::Failed(_) => row.child(button(
                "返回",
                100.,
                Button::Primary,
                true,
                cx.listener(|this, _, window, cx| this.back(window, cx)),
            )),
            Page::Done(_) => row.child(button(
                "完成",
                100.,
                Button::Primary,
                true,
                cx.listener(|this, _, window, cx| this.finish(window, cx)),
            )),
        }
    }
}

struct PathTip(String);

impl Render for PathTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        label(self.0.clone(), 13., Palette::text())
            .max_w(px(470.))
            .p(px(7.))
            .font_family(UI_FONT)
            .bg(Palette::content())
            .border_1()
            .border_color(Palette::border())
            .rounded(px(4.))
            .shadow_sm()
    }
}

impl Render for WizardApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut error = None;
        let body = match &self.page {
            Page::Options => {
                error = normalize(&self.dir).err();
                if self.options.uninstall {
                    self.uninstall(cx)
                } else {
                    self.install(cx)
                }
            }
            Page::Working(fraction, file) => Self::progress(*fraction, file),
            Page::Done(report) => self.done(report, cx),
            Page::Failed(message) => label(message.clone(), 15., Palette::error()),
        };
        let valid = error.is_none() && !self.picking_folder;
        let card = div()
            .id("card")
            .flex()
            .flex_col()
            .size_full()
            .bg(Palette::content())
            .rounded(px(9.))
            .border_1()
            .border_color(Palette::border())
            .px(px(20.))
            .py(px(14.))
            .gap(px(7.))
            .overflow_y_scroll()
            .child(body)
            .children(error.map(|message| label(message, 13., Palette::error())));
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .flex()
            .flex_col()
            .size_full()
            .font_family(UI_FONT)
            .text_size(px(15.))
            .line_height(px(22.))
            .text_color(Palette::text())
            .bg(Palette::content())
            .child(self.header())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(24.))
                    .py(px(15.))
                    .bg(rgb(0xf3f6fa))
                    .child(card),
            )
            .child(self.footer(valid, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_label_keeps_only_matching_environment_paths() {
        let entered = r"%LOCALAPPDATA%\Programs\RuTree";
        let resolved = normalize(entered).unwrap();
        assert_eq!(directory_label(entered, &resolved), entered);
        let other = r"D:\Other\RuTree";
        assert_eq!(directory_label(entered, other), other);
        assert_eq!(directory_label("d:/Other/RuTree", other), other);
    }

    fn install_options() -> Options {
        let crate::options::Action::Execute(options) =
            crate::options::parse(Path::new("setup.exe"), []).unwrap()
        else {
            unreachable!()
        };
        options
    }

    #[test]
    fn closing_completed_install_consumes_launch_once() {
        let mut options = install_options();
        let mut page = Page::Done(Report::default());
        let mut launches = 0;
        for _ in 0..2 {
            assert!(page.prepare_close(&mut options, || {
                launches += 1;
                Ok(())
            }));
        }
        assert_eq!(launches, 1);
        assert!(!options.run);
    }

    #[test]
    fn close_never_launches_when_unchecked_or_uninstalling() {
        let mut options = install_options();
        let mut page = Page::Done(Report::default());
        options.run = false;
        assert!(page.prepare_close(&mut options, || panic!("unchecked")));
        options.uninstall = true;
        options.run = true;
        assert!(page.prepare_close(&mut options, || panic!("uninstall")));
    }

    #[test]
    fn failed_launch_keeps_warning_visible_until_next_close() {
        let mut options = install_options();
        let mut page = Page::Done(Report::default());
        assert!(!page.prepare_close(&mut options, || Err(std::io::Error::other("test error"))));
        assert!(!options.run);
        assert!(matches!(&page, Page::Done(r) if r.warnings.len() == 1
            && r.warnings[0].contains("test error")));
        assert!(page.prepare_close(&mut options, || panic!("unexpected retry")));
    }

    #[test]
    fn closing_before_success_preserves_run_and_blocks_only_while_working() {
        let mut options = install_options();
        for (mut page, allowed) in [
            (Page::Options, true),
            (Page::Working(0.5, String::new()), false),
            (Page::Failed(String::new()), true),
        ] {
            assert_eq!(page.prepare_close(&mut options, || panic!()), allowed);
            assert!(options.run);
        }
    }

    #[test]
    fn start_dir_uses_existing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let current = temp.path().join("安装 目录");
        std::fs::create_dir(&current).unwrap();
        assert_eq!(start_dir(current.to_str().unwrap(), temp.path()), current);
    }

    #[test]
    fn start_dir_finds_nearest_existing_parent() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("existing");
        std::fs::create_dir(&parent).unwrap();
        let missing = parent.join("missing").join("nested");
        assert_eq!(start_dir(missing.to_str().unwrap(), temp.path()), parent);
        let file = parent.join("file");
        std::fs::write(&file, []).unwrap();
        assert_eq!(start_dir(file.to_str().unwrap(), temp.path()), parent);
    }

    #[test]
    fn start_dir_falls_back_to_default_then_home() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(start_dir("", temp.path()), temp.path());
        let fallback = start_dir("", &temp.path().join("missing"));
        assert!(fallback.is_dir());
        if let Some(home) = std::env::home_dir().filter(|home| home.is_dir()) {
            assert_eq!(fallback, home);
        } else {
            assert!(fallback.parent().is_none());
        }
    }
}
