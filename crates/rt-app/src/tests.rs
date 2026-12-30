use crate::{
    app::shortcut,
    cli::{Args, Page, PAGES},
    dialogs::labels,
    diff_view::{hunk_title, marker, DiffData},
    forms::{form_slots, validate_url},
    history::{graph_width, lane_x, segments},
    layout::visible_tabs,
    model::*,
    ops::unmerged,
    sidebar::{bookmarks, matches_filter},
    theme::Palette as P,
};
use rt_core::*;
use std::path::PathBuf;

fn args(line: &str) -> Result<Args, String> {
    Args::parse(line.split_whitespace().map(String::from))
}
#[test]
fn demo_is_isolated() {
    let demo = args("--demo").unwrap();
    assert!(demo.demo);
    assert!(demo.dir.unwrap().starts_with(std::env::temp_dir()));
    assert!(args("").unwrap().dir.is_none());
}
#[test]
fn explicit_data_dir_and_repo_are_preserved() {
    let cmd = args("--repo my-project --data-dir cache --demo").unwrap();
    assert_eq!(cmd.repo, Some("my-project".into()));
    assert_eq!(cmd.dir, Some("cache".into()))
}
#[test]
fn all_demo_views_are_parseable() {
    assert_eq!(PAGES.split_whitespace().count(), 24);
    for page in PAGES.split_whitespace() {
        let options = args(&format!("--demo-view {page}")).unwrap();
        assert!(options.demo && options.page.is_some());
        if let Some(Page::Modal(kind)) = options.page {
            let (title, button) = labels(kind);
            assert!(!title.is_empty() && !button.is_empty())
        }
    }
    assert_eq!(
        args("--demo-view file-status").unwrap().page,
        Some(Page::Tab(TabKind::FileStatus))
    );
}
#[test]
fn cli_rejects_missing_or_unknown_values() {
    for s in [
        "--bad",
        "--repo",
        "--data-dir --demo",
        "--demo-view",
        "--demo-view other",
        "--repo -V",
    ] {
        assert!(args(s).is_err(), "{s}")
    }
}
#[test]
fn help_and_version_shortcuts() {
    for opt in ["-V", "--version"] {
        assert!(args(opt).unwrap().version)
    }
    for opt in ["-h", "--help"] {
        assert!(args(opt).unwrap().help)
    }
}
#[test]
fn dimensions_are_constrained() {
    let mut p = UiPrefs {
        sidebar_width: 7.,
        details_width: 2000.,
        history_split: 2.,
        window_width: 12.,
        window_height: 300.,
        ..Default::default()
    };
    normalize(&mut p);
    assert_eq!(
        (p.sidebar_width, p.details_width, p.history_split),
        (200., 560., 0.75)
    );
    assert_eq!((p.window_width, p.window_height), (1100., 680.))
}
#[test]
fn prefs_round_trip_in_private_directory() {
    let temp = tempfile::tempdir().unwrap();
    let mut c = AppConfig::default();
    c.ui.theme = ThemeKind::Dark;
    c.ui.active_tab = TabKind::Stashes;
    c.ui.history_split = 0.55;
    c.ui.diff_wrap = true;
    c.ui.window_x = 147.;
    save_config(Some(temp.path()), &c).unwrap();
    let model = AppModel::new(Args {
        dir: Some(temp.path().into()),
        ..Default::default()
    });
    assert_eq!(model.config, c)
}
#[test]
fn reload_ticket_cannot_match_older_requests() {
    let temp = tempfile::tempdir().unwrap();
    let mut m = AppModel::new(Args {
        dir: Some(temp.path().into()),
        ..Default::default()
    });
    let old = m.ticket();
    m.search_request = m.ticket();
    m.generation = m.ticket();
    assert_ne!(m.search_request, old);
    assert_ne!(m.generation, m.search_request)
}
#[test]
fn clone_suggestions_handle_ssh_urls_windows_paths_and_trailing_slashes() {
    for s in [
        "https://example.invalid/repo.git/",
        "git@example.invalid:demo/repo.git",
        r"D:\库\repo.git",
        "repo",
    ] {
        assert_eq!(clone_name(s), "repo")
    }
    assert_eq!(clone_name("../.."), "")
}
#[test]
fn path_and_url_validation() {
    assert!(validate_url("https://example.invalid/test.git").is_ok());
    assert!(validate_url("D:/示例 仓库").is_ok());
    for s in ["", "  ", "-bad", "x\ny", "https://", "https://invalid path"] {
        assert!(validate_url(s).is_err())
    }
    assert!(required("   ", "路径").is_err());
}
#[test]
fn repository_name_validation() {
    for n in [
        ".",
        "..",
        "a/b",
        "x:y",
        "NUL",
        "COM4.txt",
        "x\\y",
        "trailing.",
        "",
    ] {
        assert!(validate_repo_name(n).is_err(), "{n}")
    }
    assert!(validate_repo_name("测试 项目").is_ok())
}
#[test]
fn git_ref_validation() {
    for s in ["feature/界面", "demo", "v2.0.0-alpha", "fix/a_b"] {
        assert!(validate_ref(s).is_ok())
    }
    for s in [
        "-b", "@", "bad.lock", "a//b", "a b", "a^", "x@{2}", "a..b", "/x", ".x", "a/", "",
    ] {
        assert!(validate_ref(s).is_err(), "{s}")
    }
}
#[test]
fn fully_qualified_revision_keeps_internal_slashes() {
    assert_eq!(ref_title("refs/remotes/origin/feat/x"), "origin/feat/x");
    assert_eq!(ref_title("refs/heads/main"), "main")
}
#[test]
fn commit_title_is_required_and_body_separated() {
    assert!(join_message("   ", "only body").is_err());
    assert_eq!(
        join_message(" fix ", " details ").unwrap(),
        "fix\n\ndetails"
    );
    assert_eq!(join_message("fix", "").unwrap(), "fix")
}
fn commit(id: &str, summary: &str, author: &str) -> Commit {
    Commit {
        id: id.into(),
        short_id: id.into(),
        parents: vec![],
        summary: summary.into(),
        body: String::new(),
        author_name: author.into(),
        author_email: String::new(),
        author_time: 0,
        author_date: String::new(),
        committer_name: String::new(),
        committer_email: String::new(),
        commit_time: 0,
        commit_date: String::new(),
        refs: vec![],
        is_head: false,
    }
}
#[test]
fn filtering_uses_original_graph_indices() {
    let h = History {
        commits: vec![
            commit("abc", "修复刷新", "Alice"),
            commit("def", "Render", "张三"),
        ],
        graph: vec![],
    };
    assert_eq!(filtered(&h, "ALI"), [0]);
    assert_eq!(filtered(&h, "修复"), [0]);
    assert_eq!(filtered(&h, "DEF"), [1]);
    assert_eq!(filtered(&h, "ren"), [1]);
    assert_eq!(filtered(&h, ""), [0, 1])
}
fn track(i: usize) -> GraphLine {
    GraphLine { lane: i, color: i }
}
#[test]
fn graph_x_and_width_include_distant_active_lanes() {
    let g = GraphRow {
        commit_id: String::new(),
        lane: 0,
        color: 1,
        tops: vec![track(12)],
        bottoms: vec![],
        parent_lanes: vec![],
    };
    assert_eq!(lane_x(0), 8.);
    assert_eq!(lane_x(3), 50.);
    assert!(
        graph_width(&History {
            commits: vec![],
            graph: vec![g]
        }) > lane_x(12)
    )
}
#[test]
fn graph_connects_ending_and_starting_tracks_only() {
    let g = GraphRow {
        commit_id: "x".into(),
        lane: 0,
        color: 0,
        tops: vec![track(0), track(1), track(2)],
        bottoms: vec![track(0), track(2), track(3)],
        parent_lanes: vec![],
    };
    let lines = segments(&g);
    let links = lines.iter().filter(|l| l.h == 2.).collect::<Vec<_>>();
    assert_eq!(links.len(), 2);
    assert_eq!((links[0].color, links[1].color), (1, 3));
    assert_eq!((links[0].w, links[1].w), (16., 44.));
    assert_eq!(lines.len(), 8)
}
#[test]
fn graph_straight_track_has_no_horizontal_segment() {
    let g = GraphRow {
        commit_id: "x".into(),
        lane: 1,
        color: 1,
        tops: vec![track(1)],
        bottoms: vec![track(1)],
        parent_lanes: vec![1],
    };
    let lines = segments(&g);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].x, lines[1].x);
    assert!(lines[0].h >= lines[1].y)
}
#[test]
fn reference_colors_differ_and_themes_switch() {
    let blue = P::reference(RefKind::Head);
    let tag = P::reference(RefKind::Tag);
    assert_ne!(blue, tag);
    assert_ne!(
        P::reference(RefKind::LocalBranch),
        P::reference(RefKind::RemoteBranch)
    );
    let light = P::content();
    P::apply(ThemeKind::Dark);
    assert_ne!(light, P::content());
    P::apply(ThemeKind::Light);
    assert!(!P::resolve_dark(ThemeKind::Light));
    assert!(P::resolve_dark(ThemeKind::Dark));
    assert!(!P::resolve_dark_with(ThemeKind::System, false));
    assert!(P::resolve_dark_with(ThemeKind::System, true));
    // Explicit themes ignore the OS preference.
    assert!(!P::resolve_dark_with(ThemeKind::Light, true));
    assert!(P::resolve_dark_with(ThemeKind::Dark, false));
    // "跟随系统" resolves to exactly one of the two concrete palettes.
    let system_dark = P::resolve_dark(ThemeKind::System);
    assert_eq!(
        P::preview(ThemeKind::System),
        P::preview(if system_dark {
            ThemeKind::Dark
        } else {
            ThemeKind::Light
        })
    );
    P::apply(ThemeKind::System);
    assert_eq!(P::is_dark(), system_dark);
    P::apply(ThemeKind::Light)
}
#[test]
fn diff_includes_hunk_and_preserves_numbers() {
    let hunk = DiffHunk {
        old_start: 5,
        old_lines: 2,
        new_start: 5,
        new_lines: 3,
        header: "fn demo".into(),
        lines: vec![],
    };
    assert_eq!(hunk_title(&hunk), "@@ -5,2 +5,3 @@ fn demo");
    assert_eq!(marker(DiffLineKind::Added), "+");
    assert_eq!(marker(DiffLineKind::Context), " ");
    let d = DiffData::new(parse_unified_diff(
        "@@ -3 +3 @@\n-old\n+new\n",
        "a",
        None,
        FileStatus::Modified,
    ));
    assert_eq!(d.rows.len(), 3);
    assert_eq!(d.rows[1].old, Some(3));
    assert_eq!(d.rows[2].new, Some(3))
}
#[test]
fn empty_binary_and_rename_diffs_are_explained() {
    let mut d = parse_unified_diff("", "b", Some("a"), FileStatus::Renamed);
    d.note = None;
    assert_eq!(
        DiffData::new(d.clone()).note.as_deref(),
        Some("仅重命名，内容未改变")
    );
    d.is_binary = true;
    assert_eq!(DiffData::new(d).note.as_deref(), Some("二进制文件"))
}
fn change(path: &str, staged: bool) -> FileChange {
    FileChange {
        path: path.into(),
        old_path: None,
        staged,
        status: FileStatus::Modified,
        additions: 0,
        deletions: 0,
    }
}
#[test]
fn work_file_selection_uses_stage_and_path() {
    let a = change("a", true);
    let b = change("a", false);
    let other = change("b", true);
    let files = [other, a, b.clone()];
    assert_eq!(choose_file(files.iter(), Some(&b)), Some(b.clone()));
    assert_eq!(
        choose_file(files[..2].iter(), Some(&b)),
        Some(files[1].clone())
    );
    assert_eq!(choose_file(files[..0].iter(), Some(&b)), None)
}
#[test]
fn conflicts_are_first() {
    let s = WorkingStatus {
        conflicts: vec![change("conflict", false)],
        staged: vec![change("staged", true)],
        ..Default::default()
    };
    assert_eq!(work_files(&s).next().unwrap().path, "conflict")
}
#[test]
fn bookmark_grouping_and_search() {
    let entry = |n: &str, g: Option<&str>| Bookmark {
        id: n.into(),
        name: n.into(),
        group: g.map(String::from),
        path: PathBuf::from(format!("work/{n}")),
    };
    let rows = [
        entry("Alpha", Some("A")),
        entry("beta", None),
        entry("gamma", Some("B")),
    ];
    assert_eq!(bookmarks(&rows, "work"), [1, 0, 2]);
    assert_eq!(bookmarks(&rows, "ALPHA"), [0]);
    assert!(matches_filter("Main", "mA"))
}
#[test]
fn shortcuts_are_scoped() {
    assert_eq!(
        shortcut("o", true, true),
        Some(Command::Show(Dialog::Clone))
    );
    for (i, (tab, _)) in TABS.iter().enumerate() {
        assert_eq!(
            shortcut(&(i + 1).to_string(), true, false),
            Some(Command::Tab(*tab))
        )
    }
    assert_eq!(shortcut("b", false, false), None);
    assert_eq!(shortcut("0", true, false), None);
    assert_eq!(shortcut("enter", true, false), Some(Command::Commit))
}
#[test]
fn form_focus_order_skips_hidden_fields() {
    assert_eq!(form_slots(Dialog::Settings, 2), [1, 2, 3]);
    assert_eq!(form_slots(Dialog::Settings, 3), [4, 5, 6, 7, 8]);
    assert_eq!(form_slots(Dialog::EditRemote, 0), [1]);
    assert!(form_slots(Dialog::Settings, 1).is_empty());
    assert_eq!(form_slots(Dialog::Tag, 0), [0, 1, 2])
}
#[test]
fn force_delete_only_after_unmerged_error() {
    assert!(unmerged("The branch 'topic' is not fully merged."));
    assert!(!unmerged("could not lock ref"))
}
#[test]
fn unicode_truncation_and_error_limit() {
    assert_eq!(compact("你好🙂abc", 4), "你好🙂…");
    assert_eq!(short_error("a\nb\nc\nd"), "a  b  c");
    assert_eq!(time_label(0, "2025-08-01 11:25"), "08-01 11:25")
}

#[test]
fn tabs_overflow_keeps_active_tab_visible() {
    let widths = vec![50., 98., 50., 50., 50., 50., 50.];
    assert_eq!(visible_tabs(&widths, 600., 2), vec![0, 1, 2, 3, 4, 5, 6]);
    // 320 - 70 (more button) fits four tabs: 50 + 98 + 50 + 50 = 248.
    assert_eq!(visible_tabs(&widths, 320., 0), vec![0, 1, 2, 3]);
    // Active tab 6 must stay visible even when it would be collapsed.
    let collapsed = visible_tabs(&widths, 260., 6);
    assert!(collapsed.contains(&6));
    assert_eq!(collapsed, vec![1, 6]);
    // Extremely narrow budget still keeps the active tab.
    assert_eq!(visible_tabs(&widths, 100., 3), vec![3]);
}

#[test]
fn history_defaults_to_current_branch_and_search_scope() {
    assert_eq!(UiPrefs::default().log_scope, LogScope::Current);
    let model = AppModel::new(args("--data-dir rutree-test-nonexistent").unwrap());
    assert!(!model.history_all);
    assert!(model.revision.is_none());
    assert_eq!(model.scope, LogScope::Current);
}
