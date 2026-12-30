use crate::{
    app::AppView,
    icons::{icon, Icon},
    model::Command,
    theme::{mono, Palette as P},
};
use gpui::{prelude::*, *};
use rt_core::{FileChange, RefLabel};

pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}
pub fn col() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}
pub fn fill_col() -> Div {
    col().flex_1().overflow_hidden()
}
pub fn space() -> Div {
    div().flex_1().min_w_0()
}
pub fn text(s: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(s.into())
}
pub fn small(s: impl Into<SharedString>) -> Div {
    text(s).text_size(px(12.)).text_color(P::secondary())
}
pub fn code(s: impl Into<SharedString>) -> Div {
    small(s).font_family(mono())
}
pub fn bold(s: impl Into<SharedString>) -> Div {
    text(s).font_weight(FontWeight::SEMIBOLD)
}
pub fn note(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.5))
        .text_color(P::secondary())
        .child(s.into())
}
pub fn empty(s: impl Into<SharedString>) -> Div {
    row()
        .flex_1()
        .min_h_0()
        .justify_center()
        .px(px(12.))
        .text_color(P::muted())
        .child(s.into())
}
pub fn line() -> Div {
    div().h(px(1.)).w_full().flex_none().bg(P::border())
}
pub fn sep() -> Div {
    div()
        .w(px(1.))
        .h(px(34.))
        .mx(px(5.))
        .flex_none()
        .bg(P::border())
}
pub fn bar(h: f32) -> Div {
    row()
        .flex_none()
        .h(px(h))
        .px(px(9.))
        .gap(px(6.))
        .border_b_1()
        .border_color(P::border())
        .bg(P::toolbar())
}
pub fn header() -> Div {
    bar(26.)
        .bg(P::header())
        .text_size(px(11.5))
        .text_color(P::secondary())
        .font_weight(FontWeight::SEMIBOLD)
}
pub fn pill(label: impl Into<SharedString>, bg: Rgba, fg: Rgba) -> Div {
    text(label)
        .flex_none()
        .px(px(5.))
        .h(px(17.))
        .line_height(px(17.))
        .rounded(px(3.))
        .text_size(px(11.))
        .bg(bg)
        .text_color(fg)
}
pub fn badge(r: &RefLabel) -> Div {
    let (bg, fg) = P::reference(r.kind);
    pill(r.name.clone(), bg, fg).max_w(px(154.))
}
pub fn dot(color: Rgba, d: f32) -> Div {
    div().size(px(d)).rounded_full().bg(color).flex_none()
}
pub fn tracking(a: u32, b: u32) -> Div {
    row()
        .gap(px(5.))
        .text_size(px(12.))
        .child(text(format!("↑{a}")).text_color(if a == 0 { P::muted() } else { P::success() }))
        .child(text(format!("↓{b}")).text_color(if b == 0 { P::muted() } else { P::error() }))
}
pub fn stats(a: u32, b: u32) -> Div {
    row()
        .gap(px(5.))
        .flex_none()
        .text_size(px(11.5))
        .font_family(mono())
        .child(text(format!("+{a}")).text_color(P::success()))
        .child(text(format!("−{b}")).text_color(P::error()))
}
pub fn file_label(f: &FileChange) -> Div {
    let name = f.display_path();
    let split = name.rfind('/').map_or(0, |i| i + 1);
    let (dir, base) = name.split_at(split);
    row()
        .gap(px(6.))
        .flex_1()
        .overflow_hidden()
        .child(
            bold(f.status.letter())
                .text_color(P::file(&f.status))
                .w(px(15.))
                .text_center()
                .flex_none(),
        )
        .child(
            row()
                .flex_1()
                .overflow_hidden()
                .when(!dir.is_empty(), |d| {
                    d.child(small(dir.to_owned()).max_w(relative(0.57)))
                })
                .child(bold(base.to_owned()).text_size(px(12.5))),
        )
}
pub fn selectable(selected: bool, h: f32) -> Div {
    row()
        .flex_none()
        .h(px(h))
        .cursor_pointer()
        .gap(px(6.))
        .px(px(9.))
        .overflow_hidden()
        .when(selected, |d| d.bg(P::selection()))
        .when(!selected, |d| d.hover(|s| s.bg(P::row_hover())))
}
#[derive(Copy, Clone, PartialEq)]
pub enum StyleKind {
    Normal,
    Primary,
    Danger,
    Quiet,
    Link,
}
pub fn action(
    id: impl Into<ElementId>,
    base: Div,
    enabled: bool,
    cx: &Context<AppView>,
    f: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
) -> Stateful<Div> {
    base.id(id)
        .when(enabled, |d| {
            d.cursor_pointer().on_click(cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                f(v, w, cx);
                cx.notify()
            }))
        })
        .when(!enabled, |d| d.opacity(0.45))
}
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: StyleKind,
    enabled: bool,
    cx: &Context<AppView>,
    f: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
) -> Stateful<Div> {
    use StyleKind::*;
    let base = row()
        .flex_none()
        .h(px(28.))
        .px(px(if kind == Quiet { 4. } else { 9. }))
        .rounded(px(3.))
        .justify_center()
        .text_size(px(12.))
        .child(text(label));
    let base = match kind {
        Normal => base.border_1().bg(P::content()).border_color(P::strong()),
        Primary => base.bg(P::accent()).text_color(P::white()),
        Danger => base.bg(P::danger()).text_color(P::white()),
        Link => base.text_color(P::accent()),
        Quiet => base.text_color(P::secondary()),
    };
    action(
        id,
        base.when(enabled, |d| {
            d.hover(move |s| match kind {
                Primary => s.bg(P::over()),
                Danger => s.opacity(0.86),
                _ => s.bg(P::hover()).text_color(P::accent()),
            })
        }),
        enabled,
        cx,
        f,
    )
}
pub fn tick(on: bool) -> Div {
    row()
        .justify_center()
        .size(px(14.))
        .flex_none()
        .rounded(px(3.))
        .border_1()
        .bg(if on { P::accent() } else { P::content() })
        .border_color(if on { P::accent() } else { P::strong() })
        .when(on, |d| d.child(icon(Icon::Check, 12., P::white())))
}
pub fn check(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    cx: &Context<AppView>,
    f: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
) -> Stateful<Div> {
    action(
        id,
        row()
            .gap(px(6.))
            .h(px(24.))
            .flex_none()
            .child(tick(on))
            .child(text(label).text_size(px(12.))),
        enabled,
        cx,
        f,
    )
}
impl AppView {
    pub fn btn(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        kind: StyleKind,
        cmd: Command,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        button(id, label, kind, self.enabled(cmd), cx, move |v, w, cx| {
            v.dispatch(cmd, w, cx)
        })
    }
    pub fn tool(
        &self,
        id: impl Into<ElementId>,
        glyph: Icon,
        cmd: Command,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        action(
            id,
            row()
                .flex_none()
                .justify_center()
                .size(px(23.))
                .rounded(px(3.))
                .hover(|s| s.bg(P::hover()))
                .child(icon(glyph, 15., P::secondary())),
            self.enabled(cmd),
            cx,
            move |v, w, cx| v.dispatch(cmd, w, cx),
        )
    }
}
