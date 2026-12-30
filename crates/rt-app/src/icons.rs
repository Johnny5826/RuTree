//! Small stroke drawings in a common 24 × 24 coordinate system.
use crate::theme::Palette as P;
use gpui::{prelude::*, *};

#[derive(Copy, Clone)]
pub enum Icon {
    Tree,
    Commit,
    Pull,
    Push,
    Fetch,
    Branch,
    Merge,
    Stash,
    Tag,
    Terminal,
    Folder,
    Refresh,
    Settings,
    Repo,
    Cloud,
    History,
    Files,
    Search,
    Copy,
    Check,
    Close,
    Expand,
    Minimize,
    Maximize,
    Restore,
}
impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Tree=>"M12 20V5M12 16Q5 16 5 10M12 13Q19 13 19 7M10 4a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M3 9a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M17 6a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M8 21h8",
            Self::Commit=>"M2 12h3M19 12h3M5 12a7 7 0 1 0 14 0a7 7 0 1 0 -14 0M9 12l2 2 4-4",
            Self::Pull=>"M12 3v13m-5-5 5 5 5-5M3 16v4h18v-4",
            Self::Push=>"M12 16V3m-5 5 5-5 5 5M3 16v4h18v-4",
            Self::Fetch=>"M6 16a4 4 0 0 1-1-7 7 7 0 0 1 14 0 4 4 0 0 1-1 7M12 10v11m-4-4 4 4 4-4",
            Self::Branch=>"M6 3v13M6 14C6 8 18 15 18 8M3.5 18.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0M15.5 5.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0",
            Self::Merge=>"M6 21V8M18 16C18 11 6 14 6 8M3.5 5.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0M15.5 18.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0",
            Self::Stash=>"M3 4h18v5H3zM5 9v11h14V9M10 13h4",
            Self::Tag=>"M3 3h9l10 10-9 9L3 12zM7 8a1 1 0 1 0 2 0a1 1 0 1 0 -2 0",
            Self::Terminal=>"M2 4h20v16H2zM6 9l3 3-3 3M12 15h4",
            Self::Folder=>"M2 6V4h7l3 3h9v3M2 6v14h17l3-10H6l-4 10",
            Self::Refresh=>"M20 10a8 8 0 1 0 0 5M20 4v6h-6",
            Self::Settings=>"M10 2h4l.7 2.6 2 .9 2.5-1.2 2 3.5-2.1 2v4.3l2.1 2-2 3.5-2.5-1.2-2 .9L14 22h-4l-.7-2.7-2-.9-2.5 1.2-2-3.5 2.1-2V9.8l-2.1-2 2-3.5 2.5 1.2 2-.9zM8.6 12a3.4 3.4 0 1 0 6.8 0a3.4 3.4 0 1 0 -6.8 0",
            Self::Repo=>"M5 3h14v18H5a2 2 0 0 1 0-4h14M3 19V5a2 2 0 0 1 2-2M8 4v8l3-2 3 2V4",
            Self::Cloud=>"M6 19a5 5 0 0 1-1-10 7 7 0 0 1 14 1 4.5 4.5 0 0 1-1 9z",
            Self::History=>"M3 11a9 9 0 1 1 2 7M2 5v6h6M12 7v6l4 2",
            Self::Files=>"M5 2h9l5 5v15H5zM13 2v6h6M9 12h6M9 16h5",
            Self::Search=>"M3 10a7 7 0 1 0 14 0a7 7 0 1 0 -14 0M15 15l6 6",
            Self::Copy=>"M9 9h12v12H9zM5 15H3V3h12v2",
            Self::Check=>"M4 12l5 5L20 6",Self::Close=>"M5 5l14 14M5 19 19 5",
            Self::Expand=>"M5 6l6 6-6 6m8-12 6 6-6 6",
            Self::Minimize=>"M5 12h14",
            Self::Maximize=>"M5 5h14v14H5z",
            Self::Restore=>"M8 8V4h12v12h-4M4 8h12v12H4z"
        }
    }
}
pub fn icon(kind: Icon, side: f32, color: Rgba) -> Svg {
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{}" fill="none" stroke="black" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
        kind.path()
    );
    svg()
        .data(data.as_bytes())
        .size(px(side))
        .flex_none()
        .text_color(color)
}
pub fn logo(side: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(side * 0.21))
        .bg(P::branch())
        .child(icon(Icon::Tree, side * 0.82, P::white()))
}
