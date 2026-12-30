//! Semantic colors. GPUI paints this single-window application on the UI thread.
use gpui::{rgb, rgba, Rgba};
use rt_core::{FileStatus, RefKind, ThemeKind};
use std::cell::Cell;

#[cfg(target_os = "macos")]
pub const UI_FONT: &str = "PingFang SC";
#[cfg(not(target_os = "macos"))]
pub const UI_FONT: &str = "Microsoft YaHei UI";
thread_local! {
    static DARK: Cell<bool> = const { Cell::new(false) };
    static HAS_MONO: Cell<bool> = const { Cell::new(false) };
}
pub fn mono() -> &'static str {
    if HAS_MONO.get() {
        "JetBrains Mono"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "Consolas"
    }
}
pub fn use_mono(enabled: bool) {
    HAS_MONO.set(enabled)
}

/// Ask Windows whether apps should use the dark theme
/// (`AppsUseLightTheme` DWORD: 0 = dark, 1 = light). Unknown/missing => light.
#[cfg(windows)]
fn system_prefers_dark() -> bool {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: *mut c_void,
            psubkey: *const u16,
            pvvalue: *const u16,
            dwflags: u32,
            pdwtype: *mut u32,
            pvdata: *mut c_void,
            pcbdata: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: *mut c_void = (0x8000_0001u32 as i32 as isize) as *mut c_void;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    const ERROR_SUCCESS: i32 = 0;
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the
    // call and `data`/`size` describe a valid DWORD output buffer.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast::<c_void>(),
            &mut size,
        )
    };
    rc == ERROR_SUCCESS && data == 0
}
#[cfg(target_os = "macos")]
fn system_prefers_dark() -> bool {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    thread_local! {
        static CACHE: RefCell<Option<(Instant, bool)>> = const { RefCell::new(None) };
    }
    CACHE.with(|cache| {
        if let Some((at, dark)) = *cache.borrow() {
            if at.elapsed() < Duration::from_millis(400) {
                return dark;
            }
        }
        let dark = std::process::Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .stdin(std::process::Stdio::null())
            .output()
            .map(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout)
                        .trim()
                        .eq_ignore_ascii_case("Dark")
            })
            .unwrap_or(false);
        *cache.borrow_mut() = Some((Instant::now(), dark));
        dark
    })
}
#[cfg(not(any(windows, target_os = "macos")))]
fn system_prefers_dark() -> bool {
    false
}

pub struct Palette;
macro_rules! colors {
    ($($name:ident: $light:expr, $dark:expr;)*)=>{$(
        pub fn $name()->Rgba{rgb(if DARK.get(){$dark}else{$light})}
    )*};
}
impl Palette {
    pub fn resolve_dark_with(kind: ThemeKind, system_dark: bool) -> bool {
        match kind {
            ThemeKind::Light => false,
            ThemeKind::Dark => true,
            ThemeKind::System => system_dark,
        }
    }
    pub fn resolve_dark(kind: ThemeKind) -> bool {
        Self::resolve_dark_with(kind, system_prefers_dark())
    }
    pub fn apply(kind: ThemeKind) {
        DARK.set(Self::resolve_dark(kind))
    }
    pub fn is_dark() -> bool {
        DARK.get()
    }
    colors! {
        window:0xeef0f2,0x1e2126; toolbar:0xf7f8f9,0x252a31; sidebar:0xf2f3f5,0x20242a;
        content:0xffffff,0x1b1e23; border:0xd5d8dd,0x343a42; strong:0xb9bec6,0x454c56;
        text:0x1f2328,0xe6e8eb; secondary:0x5c6470,0xa7adb7; muted:0x8a919c,0x7d8590;
        accent:0x1f7ae0,0x3d95f2; over:0x1668c4,0x5aa4f5; soft:0xe6f1fd,0x1f3550;
        selection:0xcfe4fb,0x26486e; hover:0xe9f2fc,0x2b3440; row_hover:0xf3f7fc,0x2b3440;
        header:0xf5f6f8,0x242931; success:0x1e8e3e,0x4cc26a; warning:0xb26a00,0xe0a030;
        error:0xd93025,0xff6b61; add_bg:0xe6ffec,0x1f3b2a; add_line:0xccffd8,0x2a4d38;
        del_bg:0xffebe9,0x472326; del_line:0xffd7d5,0x5c2b2f; hunk_bg:0xf0f5fb,0x232d3b;
        hunk_text:0x5a7599,0x8fb4e6; add_text:0x15592b,0xbcf0c7; del_text:0x892221,0xffc3bf;
        white:0xffffff,0xffffff; danger:0xc6352b,0xb23432; remote:0x617e9f,0x506e90;
        tag:0xffdf96,0xf3c571; tag_text:0x694509,0x563301; head:0x155bab,0x1769bb;
        purple:0x8655b3,0xd99dff; cyan:0x117e86,0x7bdee2; branch:0x1f7ae0,0x2d75c3;
    }
    pub fn shade() -> Rgba {
        rgba(0x00000047)
    }
    pub fn toast() -> Rgba {
        rgba(0x202a36f4)
    }
    pub fn lane(index: usize) -> Rgba {
        let values = [
            0x2f80ed, 0xe2574c, 0x27ae60, 0x9b51e0, 0xf2994a, 0x00a3a3, 0xd64fa8, 0x7a8a99,
            0xb8860b, 0x4f6bed,
        ];
        rgb(values[index % values.len()])
    }
    pub fn avatar(name: &str) -> Rgba {
        let values = [
            0x4b7faf, 0x69886d, 0x9873ab, 0x46888e, 0xae755c, 0x666fb1, 0x996781,
        ];
        rgb(values[name
            .bytes()
            .fold(0usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize))
            % values.len()])
    }
    pub fn reference(kind: RefKind) -> (Rgba, Rgba) {
        match kind {
            RefKind::Head => (Self::head(), Self::white()),
            RefKind::LocalBranch => (Self::branch(), Self::white()),
            RefKind::RemoteBranch => (Self::remote(), Self::white()),
            RefKind::Tag => (Self::tag(), Self::tag_text()),
        }
    }
    pub fn file(status: &FileStatus) -> Rgba {
        match status {
            FileStatus::Added => Self::success(),
            FileStatus::Modified => Self::accent(),
            FileStatus::Deleted | FileStatus::Conflicted => Self::error(),
            FileStatus::Renamed => Self::purple(),
            FileStatus::Copied => Self::cyan(),
            FileStatus::Untracked => Self::warning(),
            _ => Self::secondary(),
        }
    }
    pub fn preview(kind: ThemeKind) -> [Rgba; 3] {
        let dark = Self::resolve_dark(kind);
        if dark {
            [rgb(0x20242a), rgb(0x1b1e23), rgb(0x26486e)]
        } else {
            [rgb(0xf2f3f5), rgb(0xffffff), rgb(0xcfe4fb)]
        }
    }
}
