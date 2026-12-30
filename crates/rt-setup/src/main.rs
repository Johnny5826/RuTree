#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod gui;
#[cfg(windows)]
mod integration;
#[cfg_attr(not(windows), allow(dead_code))]
mod options;
#[cfg_attr(not(windows), allow(dead_code))]
mod payload;

use options::{Action, Options, HELP, PRODUCT, VERSION};
use std::{env, process::ExitCode};

#[cfg(windows)]
fn execute(options: Options) -> Result<(), String> {
    use std::path::Path;
    let dir = engine::directory(&options);
    if !options.silent {
        return gui::run(options, dir);
    }
    let dir = options::normalize(&dir)?;
    println!("安装目录  {dir}");
    let report = engine::execute(&options, &dir, |_, _| {})?;
    for warning in report.warnings {
        eprintln!("警告  {warning}");
    }
    let action = if options.uninstall {
        "已移除"
    } else {
        "已创建"
    };
    for link in report.links {
        println!("{action}快捷方式  {link}");
    }
    println!("{action}卸载项  HKCU\\{}", integration::KEY);
    if report.deferred {
        println!("退出后自动清理卸载程序和空目录");
    }
    if options.run {
        integration::launch(Path::new(&dir)).map_err(|e| format!("安装成功，启动失败。{e}"))?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn execute(_: Options) -> Result<(), String> {
    Err("安装程序仅支持 Windows".into())
}

fn dispatch() -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let args: Vec<_> = env::args_os()
        .skip(1)
        .map(|a| a.into_string().map_err(|_| "参数编码无效"))
        .collect::<Result<_, _>>()?;
    #[cfg(windows)]
    if !args.is_empty() {
        use windows_sys::Win32::System::Console::{
            AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        };
        // SAFETY: use only documented constants. Preserve redirected pipe handles.
        unsafe {
            if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
                AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }
    }
    match options::parse(&exe, args)? {
        Action::Help => println!("{HELP}"),
        Action::Version => println!("{PRODUCT} {VERSION}"),
        Action::Execute(options) => return execute(options),
    }
    Ok(())
}

fn main() -> ExitCode {
    match dispatch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{PRODUCT}  {e}");
            ExitCode::FAILURE
        }
    }
}
