use gpui::{rgb, Rgba, SharedString};
pub const UI_FONT: &str = "Microsoft YaHei UI";
pub const DEFAULT_MONO: &str = "JetBrains Mono";

/// RuTree installer palette (matches the main application's light theme).
pub struct Palette;
impl Palette {
    pub fn window() -> Rgba {
        rgb(0xeef0f2)
    }
    pub fn panel() -> Rgba {
        rgb(0xf2f3f5)
    }
    pub fn content() -> Rgba {
        rgb(0xffffff)
    }
    pub fn border() -> Rgba {
        rgb(0xd5d8dd)
    }
    pub fn text() -> Rgba {
        rgb(0x1f2328)
    }
    pub fn muted() -> Rgba {
        rgb(0x8a919c)
    }
    pub fn accent() -> Rgba {
        rgb(0x1f7ae0)
    }
    pub fn accent_light() -> Rgba {
        rgb(0xe6f1fd)
    }
    pub fn error() -> Rgba {
        rgb(0xd93025)
    }
    pub fn success() -> Rgba {
        rgb(0x1e8e3e)
    }
    pub fn warning() -> Rgba {
        rgb(0xb26a00)
    }
    pub fn hover() -> Rgba {
        rgb(0xe9f2fc)
    }
    pub fn selection() -> Rgba {
        rgb(0xcfe4fb)
    }
}

/// Translate stored filename style names into DirectWrite family names.
pub fn mono_font(family: &str) -> SharedString {
    match family
        .trim()
        .trim_end_matches(".ttf")
        .trim_end_matches("-Regular")
        .trim_end_matches("-Medium")
        .trim_end_matches("-Bold")
    {
        "" | "JetBrainsMono" => "JetBrains Mono",
        "Consola" => "Consolas",
        other => return other.to_string().into(),
    }
    .into()
}
