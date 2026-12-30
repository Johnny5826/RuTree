//! Shared GPUI controls and resources for the RuTree installer.
//! Adapted from the local RuShell ui-kit (GPUI input example, Apache-2.0;
//! see LICENSE-GPUI-APACHE).
mod icons;
mod input;
mod theme;

pub use gpui;
pub use icons::{render_image, IconCache};
pub use input::{TextInput, TextInputEvent};
pub use theme::{mono_font, Palette, DEFAULT_MONO, UI_FONT};

pub fn init(cx: &mut gpui::App, assets_dir: Option<&std::path::Path>) {
    input::bind(cx);
    if let Some(dir) = assets_dir {
        let fonts: Vec<_> = std::fs::read_dir(dir.join("fonts"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case("ttf")))
            .filter_map(|p| std::fs::read(p).ok().map(std::borrow::Cow::Owned))
            .collect();
        if !fonts.is_empty() {
            let _ = cx.text_system().add_fonts(fonts);
        }
    }
}
