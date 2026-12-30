use crate::model::*;

/// Parse unified diff text for a single known file.
///
/// File headers (`diff --git`, `---`, `+++`, `Binary files ...`) are only
/// recognised outside a hunk: inside a hunk every line is data, even when the
/// added/deleted content itself starts with `++` or `--`.
pub fn parse_unified_diff(
    text: &str,
    path: &str,
    old_path: Option<&str>,
    status: FileStatus,
) -> FileDiff {
    let mut fd = FileDiff {
        path: path.replace('\\', "/"),
        old_path: old_path.map(|x| x.replace('\\', "/")),
        status,
        is_binary: false,
        is_too_large: false,
        additions: 0,
        deletions: 0,
        hunks: Vec::new(),
        note: None,
    };
    let mut current: Option<DiffHunk> = None;
    let mut old_no = 0u32;
    let mut new_no = 0u32;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if current.is_none() {
            // Match only Git's real binary headers, never a path in `diff --git`
            // such as `a/Binary files a and b.txt`.
            if (line.starts_with("Binary files ") && line.ends_with(" differ"))
                || line == "GIT binary patch"
            {
                fd.is_binary = true;
                continue;
            }
            let Some(rest) = line.strip_prefix("@@ ") else {
                continue;
            };
            let Some(end) = rest.find(" @@") else {
                continue;
            };
            let spec = &rest[..end];
            let head = rest[end + 3..].trim().to_string();
            let mut it = spec.split_whitespace();
            let old = parse_range(it.next().unwrap_or("-0"));
            let new = parse_range(it.next().unwrap_or("+0"));
            old_no = old.0;
            new_no = new.0;
            current = Some(DiffHunk {
                old_start: old.0,
                old_lines: old.1,
                new_start: new.0,
                new_lines: new.1,
                header: head,
                lines: Vec::new(),
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@ ") {
            // The previous hunk ended; start a new one.
            if let Some(end) = rest.find(" @@") {
                if let Some(h) = current.take() {
                    fd.hunks.push(h)
                }
                let spec = &rest[..end];
                let head = rest[end + 3..].trim().to_string();
                let mut it = spec.split_whitespace();
                let old = parse_range(it.next().unwrap_or("-0"));
                let new = parse_range(it.next().unwrap_or("+0"));
                old_no = old.0;
                new_no = new.0;
                current = Some(DiffHunk {
                    old_start: old.0,
                    old_lines: old.1,
                    new_start: new.0,
                    new_lines: new.1,
                    header: head,
                    lines: Vec::new(),
                });
                continue;
            }
        }
        if line == "\\ No newline at end of file" {
            if let Some(h) = current.as_mut() {
                h.lines.push(DiffLine {
                    kind: DiffLineKind::NoNewline,
                    old_line: None,
                    new_line: None,
                    content: String::new(),
                });
            }
            continue;
        }
        let (kind, content) = match line.as_bytes().first() {
            Some(b'+') => (DiffLineKind::Added, &line[1..]),
            Some(b'-') => (DiffLineKind::Deleted, &line[1..]),
            Some(b' ') => (DiffLineKind::Context, &line[1..]),
            _ => continue,
        };
        if kind == DiffLineKind::Added {
            fd.additions += 1
        } else if kind == DiffLineKind::Deleted {
            fd.deletions += 1
        };
        let (o, n) = if kind == DiffLineKind::Added {
            (None, Some(new_no))
        } else if kind == DiffLineKind::Deleted {
            (Some(old_no), None)
        } else {
            (Some(old_no), Some(new_no))
        };
        if kind != DiffLineKind::Added {
            old_no += 1
        }
        if kind != DiffLineKind::Deleted {
            new_no += 1
        };
        if let Some(h) = current.as_mut() {
            h.lines.push(DiffLine {
                kind,
                old_line: o,
                new_line: n,
                content: content.to_string(),
            });
        }
    }
    if let Some(h) = current {
        fd.hunks.push(h)
    }
    if fd.is_binary {
        fd.note = Some("二进制文件".into())
    } else if fd.hunks.is_empty() && matches!(fd.status, FileStatus::Renamed) {
        fd.note = Some("仅重命名".into())
    };
    fd
}
fn parse_range(s: &str) -> (u32, u32) {
    let s = s.trim_start_matches(['-', '+']);
    let mut i = s.split(',');
    (
        i.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        i.next().and_then(|x| x.parse().ok()).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hunk_lines_that_look_like_file_headers() {
        let text = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1,3 +1,3 @@\n keep\n--- removed dashes\n+++ added pluses\n context\n";
        let d = parse_unified_diff(text, "a.txt", None, FileStatus::Modified);
        assert_eq!(d.hunks.len(), 1);
        assert_eq!(d.additions, 1);
        assert_eq!(d.deletions, 1);
        let h = &d.hunks[0];
        assert_eq!(h.lines.len(), 4);
        assert_eq!(h.lines[1].kind, DiffLineKind::Deleted);
        assert_eq!(h.lines[1].content, "-- removed dashes");
        assert_eq!(h.lines[2].kind, DiffLineKind::Added);
        assert_eq!(h.lines[2].content, "++ added pluses");
    }

    #[test]
    fn binary_text_inside_a_hunk_is_not_treated_as_binary() {
        let text = "@@ -1 +1 @@\n+Binary files are mentioned here\n";
        let d = parse_unified_diff(text, "a.txt", None, FileStatus::Modified);
        assert!(!d.is_binary);
        assert_eq!(d.additions, 1);
    }

    #[test]
    fn parses_multiple_hunks_and_missing_newline_markers() {
        let text = "@@ -1,2 +1,2 @@ fn a()\n one\n-two\n+TWO\n@@ -10,2 +10,3 @@ fn b()\n ten\n+eleven\n eleven\n\\ No newline at end of file\n";
        let d = parse_unified_diff(text, "x", None, FileStatus::Modified);
        assert_eq!(d.hunks.len(), 2);
        assert_eq!(d.hunks[0].header, "fn a()");
        assert_eq!(d.hunks[1].new_start, 10);
        assert_eq!(d.additions, 2);
        assert_eq!(d.deletions, 1);
        assert_eq!(
            d.hunks[1].lines.last().unwrap().kind,
            DiffLineKind::NoNewline
        );
        let added = &d.hunks[1].lines[1];
        assert_eq!(added.new_line, Some(11));
        assert_eq!(d.hunks[1].lines[2].old_line, Some(11));
        assert_eq!(d.hunks[1].lines[2].new_line, Some(12));
    }

    #[test]
    fn detects_binary_markers_outside_hunks() {
        let d = parse_unified_diff(
            "diff --git a/x b/x\nBinary files a/x and b/x differ\n",
            "x",
            None,
            FileStatus::Modified,
        );
        assert!(d.is_binary);
        assert_eq!(d.note.as_deref(), Some("二进制文件"));
        assert!(d.hunks.is_empty());
        // A text file whose path merely contains the marker phrase is not binary.
        let text = "diff --git a/Binary files a and b.txt b/Binary files a and b.txt\n@@ -1 +1 @@\n-old\n+new\n";
        let d = parse_unified_diff(text, "Binary files a and b.txt", None, FileStatus::Modified);
        assert!(!d.is_binary);
        assert_eq!(d.additions, 1);
        assert_eq!(d.deletions, 1);
    }
}
