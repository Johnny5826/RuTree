use crate::payload::valid_component;
use std::{env, path::Path};

pub const PRODUCT: &str = "RuTree";
pub const APP: &str = "RuTree.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const HELP: &str = "RuTree 安装与卸载
  RuTree-Setup-0.1.0.exe [--silent] [--dir PATH] [--no-desktop] [--no-start-menu] [--run | --no-run]
  RuTree-Setup-0.1.0.exe --uninstall [--silent] [--dir PATH] [--purge-data]
  uninstall.exe [--silent] [--dir PATH] [--purge-data]
  --silent          不显示向导，安装默认不启动应用
  --dir PATH        绝对路径，默认自动沿用已安装的 RuTree 目录，否则 %LOCALAPPDATA%\\Programs\\RuTree
  --no-desktop      不创建桌面快捷方式
  --no-start-menu   不创建开始菜单快捷方式
  --run / --no-run  安装后启动或不启动应用
  --purge-data      卸载时删除用户数据（书签、配置与窗口偏好）
  --help / --version";

#[derive(Debug)]
pub enum Action {
    Help,
    Version,
    Execute(Options),
}

#[derive(Debug, Clone)]
pub struct Options {
    pub uninstall: bool,
    pub silent: bool,
    pub dir: Option<String>,
    pub desktop: bool,
    pub start_menu: bool,
    pub run: bool,
    pub purge_data: bool,
}

pub fn parse(exe: &Path, args: impl IntoIterator<Item = String>) -> Result<Action, String> {
    let mut options = Options {
        uninstall: exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("uninstall.exe")),
        silent: false,
        dir: None,
        desktop: true,
        start_menu: true,
        run: false,
        purge_data: false,
    };
    let mut run = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--version" | "-V" => return Ok(Action::Version),
            "--silent" => options.silent = true,
            "--dir" => {
                let path = args
                    .next()
                    .filter(|p| !p.starts_with("--") && !p.trim().is_empty())
                    .ok_or("--dir 需要指定安装目录")?;
                options.dir = Some(path);
            }
            "--uninstall" => options.uninstall = true,
            "--purge-data" => options.purge_data = true,
            "--no-desktop" => options.desktop = false,
            "--no-start-menu" => options.start_menu = false,
            "--run" => run = Some(true),
            "--no-run" => run = Some(false),
            _ => return Err(format!("未知参数 {arg}，请使用 --help 查看用法")),
        }
    }
    if options.purge_data && !options.uninstall {
        return Err("--purge-data 仅适用于卸载".into());
    }
    options.run = !options.uninstall && run.unwrap_or(!options.silent);
    Ok(Action::Execute(options))
}

pub fn default_dir() -> String {
    format!(
        r"{}\Programs\{PRODUCT}",
        env::var("LOCALAPPDATA").unwrap_or_else(|_| "%LOCALAPPDATA%".into())
    )
}

/// Install target priority: explicit `--dir`, then a detected existing RuTree
/// installation (so re-running the installer upgrades in place), then the
/// per-user default directory.
pub fn choose_install_dir(explicit: Option<&str>, detected: Option<&str>) -> String {
    explicit
        .map(str::to_owned)
        .or_else(|| detected.map(str::to_owned))
        .unwrap_or_else(default_dir)
}

fn expand(mut input: &str) -> Result<String, String> {
    let mut out = String::new();
    while let Some((head, rest)) = input.split_once('%') {
        out.push_str(head);
        let Some((name, tail)) = rest.split_once('%') else {
            out.push('%');
            out.push_str(rest);
            return Ok(out);
        };
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push('%');
            input = rest;
            continue;
        }
        out.push_str(&env::var(name).map_err(|_| format!("未定义环境变量 %{name}%"))?);
        input = tail;
    }
    out.push_str(input);
    Ok(out)
}

pub fn within(path: &str, root: &str) -> bool {
    let path = path.to_lowercase();
    let root = root.trim_end_matches('\\').to_lowercase();
    path == root
        || path
            .strip_prefix(&root)
            .is_some_and(|s| s.starts_with('\\'))
}

pub fn normalize(input: &str) -> Result<String, String> {
    let expanded = expand(input)?.replace('/', "\\");
    let path = expanded.trim_end_matches('\\');
    if path.len() < 4
        || !path.as_bytes()[0].is_ascii_alphabetic()
        || !path.as_bytes()[1..].starts_with(b":\\")
    {
        return Err("请指定本地盘符下的绝对路径，不能使用根目录".into());
    }
    let tail = &path[3..];
    if !tail.split('\\').all(valid_component) {
        return Err("目录包含非法字符、保留名称、空段或末尾点号和空格".into());
    }
    let first = tail.split('\\').next().unwrap().to_ascii_lowercase();
    if matches!(
        first.as_str(),
        "windows"
            | "system32"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "system volume information"
            | "$recycle.bin"
            | "recovery"
    ) || [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ]
    .iter()
    .filter_map(|key| env::var(key).ok())
    .any(|root| within(path, &root))
        || ["USERPROFILE", "APPDATA", "LOCALAPPDATA", "SystemRoot"]
            .iter()
            .filter_map(|key| env::var(key).ok())
            .any(|root| within(&root, path))
    {
        return Err("不能选择系统目录或用户根目录".into());
    }
    Ok(format!("{}{}", path[..1].to_ascii_uppercase(), &path[1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli(exe: &str, args: &[&str]) -> Result<Action, String> {
        parse(Path::new(exe), args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn help_matches_distribution_names() {
        assert_eq!(PRODUCT, "RuTree");
        assert_eq!(APP, format!("{PRODUCT}.exe"));
        assert!(HELP.starts_with("RuTree 安装与卸载"));
        assert!(HELP.contains(&format!("{PRODUCT}-Setup-{VERSION}.exe --uninstall")));
        assert!(HELP.contains(r"%LOCALAPPDATA%\Programs\RuTree"));
    }

    #[test]
    fn cli_defaults_and_overrides() {
        let Action::Execute(gui) = cli("setup.exe", &[]).unwrap() else {
            panic!()
        };
        assert!(gui.desktop && gui.start_menu && gui.run && !gui.purge_data);
        let Action::Execute(s) = cli(
            "setup.exe",
            &[
                "--silent",
                "--dir",
                "D:/My App",
                "--no-desktop",
                "--no-start-menu",
                "--no-run",
            ],
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(s.dir.as_deref(), Some("D:/My App"));
        assert!(s.silent && !s.desktop && !s.start_menu && !s.run);
        for (flags, expected) in [(vec!["--silent"], false), (vec!["--silent", "--run"], true)] {
            assert!(
                matches!(cli("setup.exe", &flags), Ok(Action::Execute(o)) if o.run == expected)
            );
        }
        assert!(matches!(cli("setup.exe", &["--help"]), Ok(Action::Help)));
        assert!(matches!(
            cli("setup.exe", &["--version"]),
            Ok(Action::Version)
        ));
        for flags in [
            vec!["--dir"],
            vec!["--dir", "--run"],
            vec!["--unknown"],
            vec!["--purge-data"],
        ] {
            assert!(cli("setup.exe", &flags).is_err());
        }
    }

    #[test]
    fn data_is_preserved_unless_explicitly_requested() {
        assert!(
            matches!(cli("UNINSTALL.EXE", &["--silent"]), Ok(Action::Execute(o))
            if o.uninstall && !o.purge_data && !o.run)
        );
        assert!(
            matches!(cli("setup.exe", &["--uninstall", "--purge-data"]), Ok(Action::Execute(o))
            if o.uninstall && o.purge_data)
        );
    }

    #[test]
    fn directories_and_environment() {
        assert_eq!(normalize("d:/My App/测试/").unwrap(), r"D:\My App\测试");
        assert!(default_dir().ends_with(r"\Programs\RuTree"));
        assert_eq!(choose_install_dir(None, Some(r"D:\RuTree")), r"D:\RuTree");
        assert_eq!(
            choose_install_dir(Some(r"E:\Custom"), Some(r"D:\RuTree")),
            r"E:\Custom"
        );
        assert_eq!(choose_install_dir(None, None), default_dir());
        assert_eq!(normalize("e:/RuTree").unwrap(), r"E:\RuTree");
        if env::var_os("LOCALAPPDATA").is_some() {
            assert_eq!(
                normalize(r"%LOCALAPPDATA%\Programs\RuTree").unwrap(),
                normalize(&default_dir()).unwrap()
            );
        }
        assert!(!within(r"C:\MyApp2", r"C:\MyApp"));
        for invalid in [
            "",
            "x",
            "D:",
            "D:/",
            "C:/WINDOWS/System32/x",
            "D:/System32",
            "D:/..",
            "D:/./a",
            "c:/x/../y",
            "D:/aux.dat",
            "//host/share",
            "c:/name?x",
            "C:/x:y",
            "C:/x*bad",
            "F:/x. ",
            "c:/x\0",
            "%FS_NO_SUCH_VAR_47%/x",
        ] {
            assert!(normalize(invalid).is_err(), "{invalid:?}");
        }
    }
}
