// Release builds are GUI-subsystem binaries: launching RuTree from Explorer or a
// shortcut must not open a black console window. Debug builds keep the console
// for development logs and tests.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod changes;
mod cli;
mod commands;
mod dialogs;
mod diff_view;
mod forms;
mod history;
mod icons;
mod input;
mod layout;
mod lists;
mod menus;
mod model;
mod ops;
mod repository;
mod sidebar;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use app::AppView;
use gpui::*;
use model::AppModel;
use rt_core::{UiPrefs, APP_VERSION};
use std::{borrow::Cow, path::PathBuf};

fn initial_bounds(p: &UiPrefs, cx: &App) -> WindowBounds {
    let mut extent = size(px(p.window_width), px(p.window_height));
    let bounds = if let Some(display) = cx.primary_display() {
        let screen = display.bounds();
        extent.width = extent.width.min(screen.size.width.max(px(1100.)));
        extent.height = extent
            .height
            .min((screen.size.height - px(54.)).max(px(680.)));
        let x = if p.window_x == 0. {
            screen.left() + (screen.size.width - extent.width) / 2.
        } else {
            px(p.window_x)
        };
        let y = if p.window_y == 0. {
            screen.top() + (screen.size.height - extent.height) / 2.
        } else {
            px(p.window_y)
        };
        Bounds::new(
            point(
                x.max(screen.left())
                    .min((screen.right() - extent.width).max(screen.left())),
                y.max(screen.top())
                    .min((screen.bottom() - extent.height).max(screen.top())),
            ),
            extent,
        )
    } else {
        Bounds::centered(None, extent, cx)
    };
    if p.window_maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}
fn fonts(cx: &mut App) {
    let mut dirs = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        dirs.push(exe_dir.join("assets/fonts"));
        // macOS .app bundle: Contents/MacOS/RuTree + Contents/Resources/assets/fonts
        dirs.push(exe_dir.join("../Resources/assets/fonts"));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"));
    for dir in dirs {
        let mut has_mono = false;
        let files = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ttf")))
            .filter_map(|p| {
                let bytes = std::fs::read(&p).ok()?;
                has_mono |= p
                    .file_stem()
                    .is_some_and(|s| s.to_string_lossy().starts_with("JetBrainsMono"));
                Some(Cow::Owned(bytes))
            })
            .collect::<Vec<_>>();
        if !files.is_empty() && cx.text_system().add_fonts(files).is_ok() {
            theme::use_mono(has_mono);
            break;
        }
    }
}
/// When the GUI-subsystem release executable is started from a terminal with
/// CLI arguments (--help/--version/--demo...), attach to the parent console so
/// stdout/stderr still reach that terminal without creating a new window.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(std_handle: u32) -> *mut std::ffi::c_void;
    }
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // (DWORD)-11
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX; // (DWORD)-1
                                                 // SAFETY: documented Win32 calls with constant arguments; no pointers are dereferenced.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
#[cfg(not(windows))]
fn attach_console() {}

fn main() {
    if std::env::args_os().len() > 1 {
        attach_console();
    }
    let args = match cli::Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2)
        }
    };
    if args.help {
        println!("{}\n\n演示页面\n  {}", cli::HELP, cli::PAGES);
        return;
    }
    if args.version {
        println!("RuTree {APP_VERSION}");
        return;
    }
    let model = AppModel::new(args);
    gpui_platform::application().run(move |cx: &mut App| {
        fonts(cx);
        input::bind(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut titlebar = TitlebarOptions {
            title: Some("RuTree".into()),
            // Hide the native caption: the app draws its own single title/menu
            // bar (Windows caption buttons on the right; macOS traffic lights
            // overlaid on the left of the same 32px bar).
            appears_transparent: true,
            ..Default::default()
        };
        #[cfg(target_os = "macos")]
        {
            titlebar.traffic_light_position = Some(point(px(12.), px(8.)));
        }
        let options = WindowOptions {
            window_bounds: Some(initial_bounds(&model.config.ui, cx)),
            window_min_size: Some(size(px(1100.), px(680.))),
            titlebar: Some(titlebar),
            ..Default::default()
        };
        let window = cx.open_window(options, move |w, cx| {
            cx.new(|cx| AppView::new(model, w, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(err) = window.await {
                eprintln!("无法创建 RuTree 窗口 {err}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
