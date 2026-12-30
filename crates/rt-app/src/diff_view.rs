use crate::{
    app::AppView,
    icons::Icon,
    model::{Command, Preview},
    theme::{mono, Palette as P},
    widgets::*,
};
use gpui::{prelude::*, *};
use rt_core::{DiffHunk, DiffLineKind, FileDiff, FileStatus};
use std::ops::Range;

pub struct DiffData {
    pub rows: Vec<Line>,
    pub widest: usize,
    pub note: Option<String>,
    pub adds: u32,
    pub dels: u32,
}
pub struct Line {
    pub kind: Option<DiffLineKind>,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}
pub fn hunk_title(h: &DiffHunk) -> String {
    format!(
        "@@ -{},{} +{},{} @@ {}",
        h.old_start, h.old_lines, h.new_start, h.new_lines, h.header
    )
    .trim_end()
    .to_owned()
}
pub fn marker(kind: DiffLineKind) -> &'static str {
    match kind {
        DiffLineKind::Added => "+",
        DiffLineKind::Deleted => "−",
        _ => " ",
    }
}
impl DiffData {
    pub fn new(diff: FileDiff) -> Self {
        let mut rows = Vec::new();
        for h in diff.hunks {
            rows.push(Line {
                kind: None,
                old: None,
                new: None,
                text: hunk_title(&h),
            });
            for line in h.lines {
                rows.push(Line {
                    kind: Some(line.kind),
                    old: line.old_line,
                    new: line.new_line,
                    text: if line.kind == DiffLineKind::NoNewline {
                        "\\ No newline at end of file".into()
                    } else {
                        line.content.replace('\t', "    ")
                    },
                })
            }
        }
        let widest = rows
            .iter()
            .enumerate()
            .max_by_key(|(_, line)| {
                let text_width = line
                    .text
                    .chars()
                    .map(|c| if c.is_ascii() { 1 } else { 2 })
                    .sum::<usize>();
                text_width + if line.kind.is_none() { 0 } else { 15 }
            })
            .map_or(0, |(i, _)| i);
        let note = diff.note.or_else(|| {
            if diff.is_binary {
                Some("二进制文件".into())
            } else if diff.is_too_large {
                Some("文件过大，无法显示差异".into())
            } else if rows.is_empty() && diff.status == FileStatus::Renamed {
                Some("仅重命名，内容未改变".into())
            } else {
                None
            }
        });
        Self {
            rows,
            widest,
            note,
            adds: diff.additions,
            dels: diff.deletions,
        }
    }
}
fn number(line: Option<u32>, bg: Rgba) -> Div {
    div()
        .flex_none()
        .w(px(44.))
        .pr(px(6.))
        .text_right()
        .text_color(P::muted())
        .bg(bg)
        .border_r_1()
        .border_color(P::border())
        .child(line.map(|n| n.to_string()).unwrap_or_default())
}
fn draw_line(line: &Line, wrap: bool) -> Div {
    use DiffLineKind::*;
    let base = row()
        .items_stretch()
        .font_family(mono())
        .text_size(px(12.))
        .line_height(px(19.))
        .when(!wrap, |d| d.h(px(19.)).whitespace_nowrap())
        .when(wrap, |d| d.min_h(px(19.)).w_full().whitespace_normal());
    let Some(kind) = line.kind else {
        return base
            .bg(P::hunk_bg())
            .text_color(P::hunk_text())
            .px(px(10.))
            .child(
                div()
                    .when(wrap, |d| d.flex_1().min_w_0())
                    .child(line.text.clone()),
            );
    };
    let (bg, gutter, fg) = match kind {
        Added => (P::add_bg(), P::add_line(), P::add_text()),
        Deleted => (P::del_bg(), P::del_line(), P::del_text()),
        NoNewline => (P::content(), P::header(), P::muted()),
        Context => (P::content(), P::header(), P::text()),
    };
    base.bg(bg)
        .text_color(fg)
        .child(number(line.old, gutter))
        .child(number(line.new, gutter))
        .child(
            div()
                .w(px(16.))
                .text_center()
                .flex_none()
                .child(marker(kind)),
        )
        .child(
            div()
                .when(wrap, |d| d.flex_1().min_w_0().whitespace_normal())
                .when(!wrap, |d| d.flex_none().whitespace_nowrap())
                .when(kind == NoNewline, |d| d.italic())
                .pr(px(10.))
                .child(line.text.clone()),
        )
}
fn data(p: &Preview) -> Option<&DiffData> {
    p.result.as_ref()?.as_ref().ok()
}
impl AppView {
    pub fn diff(&self, cx: &Context<Self>) -> Div {
        let preview = self.m.preview();
        let wrap = self.m.config.ui.diff_wrap;
        let Some(file) = &preview.file else {
            return fill_col().child(empty("选择文件以查看差异").text_size(px(14.)));
        };
        let mut tools = bar(30.).child(file_label(file));
        if let Some(d) = data(preview) {
            tools = tools.child(stats(d.adds, d.dels))
        }
        tools = tools
            .child(check(
                "wrap",
                "自动换行",
                wrap,
                self.enabled(Command::Wrap),
                cx,
                |v, w, cx| v.dispatch(Command::Wrap, w, cx),
            ))
            .child(self.tool("path", Icon::Copy, Command::CopyPath, cx));
        let mut base = fill_col().bg(P::content()).child(tools);
        let diff = match &preview.result {
            None => return base.child(empty("正在加载差异…")),
            Some(Err(e)) => return base.child(empty(e.clone()).text_color(P::error())),
            Some(Ok(diff)) => diff,
        };
        if diff.rows.is_empty() {
            return base.child(empty(diff.note.as_deref().unwrap_or("没有差异").to_owned()));
        }
        if let Some(note) = &diff.note {
            base = base.child(small(note.clone()).px(px(9.)).bg(P::hunk_bg()))
        }
        if wrap {
            if let Some(state) = &preview.wrapped {
                base = base.child(
                    list(
                        state.clone(),
                        cx.processor(|v, i, _, _| {
                            data(v.m.preview())
                                .and_then(|d| d.rows.get(i))
                                .map(|l| draw_line(l, true))
                                .unwrap_or_else(div)
                                .into_any_element()
                        }),
                    )
                    .flex_1()
                    .w_full(),
                )
            }
        } else {
            let lines = uniform_list(
                "diff-lines",
                diff.rows.len(),
                cx.processor(|v, range: Range<usize>, _, _| {
                    let Some(d) = data(v.m.preview()) else {
                        return Vec::new();
                    };
                    range
                        .filter_map(|i| d.rows.get(i).map(|l| draw_line(l, false)))
                        .collect()
                }),
            )
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .with_width_from_item(Some(diff.widest))
            .track_scroll(&preview.scroll)
            .size_full();
            base = base.child(fill_col().child(lines))
        }
        base
    }
}
