use crate::options::{Options, APP, PRODUCT, VERSION};
use std::{
    env, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

pub const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree";
const SOFTWARE: &str = r"Software\RuTree";
const SHORTCUTS: &str = include_str!("shortcuts.ps1");
const CLEANUP: &str = include_str!("cleanup.ps1");
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn dates() -> (String, String) {
    let mut now = SYSTEMTIME::default();
    // SAFETY: GetLocalTime writes one SYSTEMTIME to this valid pointer.
    unsafe { GetLocalTime(&mut now) };
    let SYSTEMTIME {
        wYear: y,
        wMonth: m,
        wDay: d,
        wHour: h,
        wMinute: min,
        wSecond: s,
        ..
    } = now;
    (
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}"),
        format!("{y:04}{m:02}{d:02}"),
    )
}

fn values(dir: &str, date: &str) -> [(&'static str, String); 8] {
    let uninstall = format!(r#""{dir}\uninstall.exe" --uninstall"#);
    [
        ("DisplayName", format!("{PRODUCT} {VERSION}")),
        ("DisplayVersion", VERSION.into()),
        ("Publisher", "OPC".into()),
        ("DisplayIcon", format!(r#""{dir}\{APP}""#)),
        ("InstallLocation", dir.into()),
        ("UninstallString", uninstall.clone()),
        ("QuietUninstallString", format!("{uninstall} --silent")),
        ("InstallDate", date.into()),
    ]
}

pub fn register(dir: &str, bytes: u64, date: &str) -> io::Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(KEY)?;
    for (name, value) in values(dir, date) {
        key.set_value(name, &value)?;
    }
    let kb = bytes.div_ceil(1024).min(u32::MAX as u64) as u32;
    key.set_value("EstimatedSize", &kb)?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    let (software, _) = hkcu.create_subkey(SOFTWARE)?;
    software.set_value("InstallDir", &dir)
}

pub fn location() -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(KEY)
        .ok()?
        .get_value("InstallLocation")
        .ok()
}

/// Read the previously installed directory from either registry location,
/// accepting only paths that still contain a RuTree installation.
pub fn detected_install() -> Option<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut raw = hkcu
        .open_subkey(KEY)
        .ok()
        .and_then(|key| key.get_value::<String, _>("InstallLocation").ok());
    if raw.as_deref().is_none_or(|s| s.trim().is_empty()) {
        raw = hkcu
            .open_subkey(SOFTWARE)
            .ok()
            .and_then(|key| key.get_value::<String, _>("InstallDir").ok());
    }
    let dir = crate::options::normalize(raw.as_deref()?.trim()).ok()?;
    let path = Path::new(&dir);
    (path.is_dir() && (path.join(APP).is_file() || path.join("install.json").is_file()))
        .then_some(dir)
}

pub fn unregister(dir: &str) -> io::Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for (key, field) in [(KEY, "InstallLocation"), (SOFTWARE, "InstallDir")] {
        let reg = match hkcu.open_subkey(key) {
            Ok(reg) => reg,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        // A different installation may now own the per-user entry.
        if reg
            .get_value::<String, _>(field)
            .is_ok_and(|val| val.to_lowercase() == dir.to_lowercase())
        {
            hkcu.delete_subkey(key)?;
        }
    }
    Ok(())
}

fn powershell(script: &str, dir: &Path) -> Command {
    let system = PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32");
    let mut cmd = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"));
    cmd.current_dir(system)
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script.trim_start_matches('\u{feff}'),
        ])
        .env("RT_DIR", dir)
        .stdin(Stdio::null());
    cmd
}

pub fn shortcuts(options: &Options, dir: &Path, warnings: &mut Vec<String>) -> Vec<String> {
    let desktop = options.desktop || options.uninstall;
    let menu = options.start_menu || options.uninstall;
    if !desktop && !menu {
        return vec![];
    }
    let result = powershell(SHORTCUTS, dir)
        .env("RT_DESKTOP", u8::from(desktop).to_string())
        .env("RT_MENU", u8::from(menu).to_string())
        .env("RT_REMOVE", u8::from(options.uninstall).to_string())
        .output();
    match result {
        Ok(out) => {
            for line in String::from_utf8_lossy(&out.stderr).lines() {
                warnings.push(format!("快捷方式处理失败，{line}"));
            }
            if !out.status.success() && out.stderr.is_empty() {
                warnings.push(format!("快捷方式处理失败，{}", out.status));
            }
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(String::from)
                .collect()
        }
        Err(e) => {
            warnings.push(format!("无法处理快捷方式，{e}"));
            vec![]
        }
    }
}

pub fn schedule_cleanup(dir: &Path) -> io::Result<()> {
    powershell(CLEANUP, dir)
        .env("RT_PID", std::process::id().to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

pub fn launch(dir: &Path) -> io::Result<()> {
    Command::new(dir.join(APP))
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_command_quotes_and_values() {
        let pairs = values(r"D:\Test App", "20261229");
        assert_eq!(
            KEY,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree"
        );
        assert_eq!(SOFTWARE, r"Software\RuTree");
        assert!(pairs.contains(&("DisplayName", format!("RuTree {VERSION}"))));
        assert!(pairs.contains(&("DisplayIcon", r#""D:\Test App\RuTree.exe""#.into())));
        assert!(pairs.contains(&("InstallLocation", r"D:\Test App".into())));
        assert!(pairs.contains(&(
            "UninstallString",
            r#""D:\Test App\uninstall.exe" --uninstall"#.into()
        )));
        assert!(pairs.contains(&(
            "QuietUninstallString",
            r#""D:\Test App\uninstall.exe" --uninstall --silent"#.into()
        )));
        assert!(pairs.contains(&("InstallDate", "20261229".into())));
    }

    #[test]
    fn paths_are_data_never_powershell_code() {
        let path = Path::new(r"D:\It's Mine & $(exit 7); [x]");
        for script in [SHORTCUTS, CLEANUP] {
            let cmd = powershell(script, path);
            assert!(cmd
                .get_args()
                .last()
                .unwrap()
                .to_string_lossy()
                .starts_with("$ErrorActionPreference"));
            assert!(cmd
                .get_args()
                .all(|s| !s.to_string_lossy().contains("It's Mine")));
            assert!(cmd
                .get_envs()
                .any(|(k, v)| k == "RT_DIR" && v == Some(path.as_os_str())));
            assert!(script.contains("$env:RT_DIR"));
            assert!(!script.contains("Remove-Item"));
        }
        assert!(CLEANUP.contains("Delete($dir, $false)"));
        assert!(CLEANUP.contains("WaitForExit"));
    }
}
