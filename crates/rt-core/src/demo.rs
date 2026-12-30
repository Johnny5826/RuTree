use crate::process::{Git, GitError, GitResult};
use std::fs;
use std::path::{Path, PathBuf};

/// Create (or safely recreate) a deterministic demo repository used by
/// `rutree --demo`, screenshots and manual acceptance.
///
/// Layout: 24 commits on `main`/`develop`/`feature/graph-lanes`/
/// `feature/diff-viewer`, two merge commits, lightweight `v0.1.0` and
/// annotated `v0.2.0`, a bare `origin` next to the repository, `main` ahead by
/// one commit, one stash and staged / unstaged / untracked worktree changes.
pub(crate) fn create_demo(git: &Git, dir: &Path) -> GitResult<PathBuf> {
    if dir.exists() {
        let marked = dir.join(".rutree-demo").exists();
        let empty = dir.is_dir() && fs::read_dir(dir).map_err(GitError::from)?.next().is_none();
        if !marked && !empty {
            return Err(GitError {
                message: "演示目录不是空目录且没有 .rutree-demo 标记".into(),
            });
        }
        if marked {
            fs::remove_dir_all(dir)?;
        }
    }
    fs::create_dir_all(dir)?;
    let name = dir
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or("rutree-demo");
    let root = git.init_repo(dir.parent().unwrap_or_else(|| Path::new(".")), name)?;
    git.run(
        Some(&root),
        &["config".into(), "user.name".into(), "RuTree Demo".into()],
    )?;
    git.run(
        Some(&root),
        &[
            "config".into(),
            "user.email".into(),
            "demo@rutree.invalid".into(),
        ],
    )?;

    // --- Initial repository layout -------------------------------------
    fs::write(root.join(".rutree-demo"), "RuTree demo repository\n")?;
    fs::write(root.join(".gitignore"), "target/\n.rutree-demo\n")?;
    commit(
        git,
        &root,
        &["初始化 RuTree 演示仓库"],
        "张伟",
        "zhang@example.com",
        2,
    )?;

    fs::create_dir_all(root.join("src"))?;
    fs::create_dir_all(root.join("docs"))?;
    write(
        &root,
        "README.md",
        "# RuTree\n\nRuTree 是一个使用 Rust 与 GPUI 构建的 Git 图形客户端，界面风格致敬 SourceTree。\n\n## 功能\n\n- 彩色提交图与历史浏览\n- 文件状态页暂存、取消暂存与提交\n- 分支、标签、远程与储藏管理\n- 统一 Diff 查看器\n",
    )?;
    write(
        &root,
        "src/main.rs",
        "mod ui;\n\nfn main() {\n    println!(\"RuTree demo\");\n    ui::render_sidebar();\n}\n",
    )?;
    write(
        &root,
        "src/ui.rs",
        "pub fn render_sidebar() {\n    // 书签与分支树\n    println!(\"sidebar\");\n}\n\npub fn render_toolbar() {\n    println!(\"toolbar\");\n}\n",
    )?;
    commit(
        git,
        &root,
        &["Add project README and entry point"],
        "Alice Smith",
        "alice@example.com",
        3,
    )?;

    for i in 0..6 {
        write(
            &root,
            &format!("src/module{}.rs", i + 1),
            &format!(
                "/// 模块 {}：演示用的功能占位。\npub fn feature_{}() -> &'static str {{\n    \"ready\"\n}}\n",
                i + 1,
                i + 1
            ),
        )?;
        let (author, email) = if i % 2 == 0 {
            ("Alice Smith", "alice@example.com")
        } else {
            ("李明", "liming@example.com")
        };
        commit(
            git,
            &root,
            &[&format!("Implement module {}", i + 1)],
            author,
            email,
            4 + i as i64,
        )?;
    }

    // --- develop: graph lane work + first merge ------------------------
    let _ = git.create_branch(&root, "develop", None, true)?;
    for i in 0..5 {
        if i == 0 {
            write(
                &root,
                "src/graph.rs",
                "pub const LANE_HEIGHT: f32 = 27.0;\n\npub fn lane_x(lane: usize) -> f32 {\n    8.0 + lane as f32 * 14.0\n}\n\npub fn draw_graph() {\n    // lanes\n}\n",
            )?;
        } else if i == 1 {
            write(
                &root,
                "src/graph.rs",
                "pub const LANE_HEIGHT: f32 = 27.0;\n\npub fn lane_x(lane: usize) -> f32 {\n    8.0 + lane as f32 * 14.0\n}\n\npub fn lane_color(index: usize) -> usize {\n    index % 10\n}\n\npub fn draw_graph() {\n    // lanes and merge connectors\n}\n",
            )?;
        } else {
            write(
                &root,
                &format!("src/graph_lane_{}.rs", i - 1),
                &format!("pub const LANE_{}: usize = {};\n", i - 1, i - 1),
            )?;
        }
        let message = match i {
            0 => "Develop graph lane 1".to_string(),
            1 => "Develop graph lane 2".to_string(),
            2 => "Develop graph lane 3".to_string(),
            3 => "Develop graph lane 4".to_string(),
            _ => "Develop graph lane 5".to_string(),
        };
        commit(
            git,
            &root,
            &[&message],
            "李明",
            "liming@example.com",
            11 + i as i64,
        )?;
    }
    let _ = git.checkout_branch(&root, "main")?;
    merge(
        git,
        &root,
        "develop",
        "Merge branch 'develop' into main",
        "Alice Smith",
        "alice@example.com",
        16,
    )?;
    let _ = git.tag(&root, "v0.1.0", None, None)?;

    write(
        &root,
        "docs/CHANGELOG.md",
        "## 0.2.0\n\n- 彩色提交图与多轨合并连线\n- 统一 Diff 查看器\n- 文件状态页暂存与提交\n\n## 0.1.0\n\n- 初始版本：书签、历史与分支列表\n",
    )?;
    commit(
        git,
        &root,
        &["Document the merged graph work"],
        "Alice Smith",
        "alice@example.com",
        17,
    )?;

    // --- feature/graph-lanes -------------------------------------------
    let _ = git.create_branch(&root, "feature/graph-lanes", None, true)?;
    write(
        &root,
        "src/graph_lanes.rs",
        "pub fn lanes_for_commit(lane: usize) -> Vec<usize> {\n    vec![lane, lane + 1]\n}\n",
    )?;
    commit(
        git,
        &root,
        &["Graph lanes: iteration 1"],
        "陈晨",
        "chen@example.com",
        18,
    )?;
    write(
        &root,
        "src/graph_lane_1.rs",
        "pub const LANE_1: usize = 1;\npub const LANE_GAP: f32 = 14.0;\n",
    )?;
    write(
        &root,
        "src/graph.rs",
        "pub const LANE_HEIGHT: f32 = 27.0;\n\npub fn lane_x(lane: usize) -> f32 {\n    8.0 + lane as f32 * 14.0\n}\n\npub fn lane_color(index: usize) -> usize {\n    index % 10\n}\n\npub fn merge_connector(from: usize, to: usize) -> (f32, f32) {\n    (lane_x(from), lane_x(to))\n}\n\npub fn draw_graph() {\n    // lanes, colors and merge connectors\n}\n",
    )?;
    commit(
        git,
        &root,
        &["Graph lanes: iteration 2"],
        "陈晨",
        "chen@example.com",
        19,
    )?;
    write(
        &root,
        "src/graph_lane_2.rs",
        "pub const LANE_2: usize = 2;\npub const MAX_LANES: usize = 8;\n",
    )?;
    commit(
        git,
        &root,
        &["Graph lanes: iteration 3"],
        "陈晨",
        "chen@example.com",
        20,
    )?;
    let _ = git.checkout_branch(&root, "main")?;
    merge(
        git,
        &root,
        "feature/graph-lanes",
        "Merge branch 'feature/graph-lanes'",
        "Alice Smith",
        "alice@example.com",
        21,
    )?;

    // --- feature/diff-viewer -------------------------------------------
    let _ = git.create_branch(&root, "feature/diff-viewer", None, true)?;
    write(
        &root,
        "src/diff_view.rs",
        "pub struct Hunk {\n    pub old_start: u32,\n    pub new_start: u32,\n}\n\npub fn render_hunk() {\n    // 渲染新增与删除行\n}\n",
    )?;
    commit(
        git,
        &root,
        &["Diff viewer hunk 1"],
        "Bob Jones",
        "bob@example.com",
        22,
    )?;
    write(
        &root,
        "src/diff_view.rs",
        "pub struct Hunk {\n    pub old_start: u32,\n    pub new_start: u32,\n    pub header: String,\n}\n\npub fn render_hunk() {\n    // 渲染新增、删除与上下文行\n}\n\npub fn render_line_number(n: u32) -> String {\n    format!(\"{n:>4}\")\n}\n",
    )?;
    commit(
        git,
        &root,
        &["Diff viewer hunk 2"],
        "Bob Jones",
        "bob@example.com",
        23,
    )?;
    write(
        &root,
        "src/diff_view.rs",
        "pub struct Hunk {\n    pub old_start: u32,\n    pub new_start: u32,\n    pub header: String,\n    pub lines: Vec<String>,\n}\n\npub fn render_hunk() {\n    // 渲染新增、删除与上下文行\n}\n\npub fn render_line_number(n: u32) -> String {\n    format!(\"{n:>4}\")\n}\n\npub fn side_by_side() -> bool {\n    false\n}\n",
    )?;
    write(
        &root,
        "src/ui.rs",
        "pub fn render_sidebar() {\n    // 书签与分支树\n    println!(\"sidebar\");\n}\n\npub fn render_toolbar() {\n    println!(\"toolbar\");\n}\n\npub fn render_diff_panel() {\n    println!(\"diff panel\");\n}\n",
    )?;
    commit(
        git,
        &root,
        &["Diff viewer hunk 3"],
        "Bob Jones",
        "bob@example.com",
        24,
    )?;
    let _ = git.checkout_branch(&root, "main")?;
    merge(
        git,
        &root,
        "feature/diff-viewer",
        "Merge branch 'feature/diff-viewer'",
        "Alice Smith",
        "alice@example.com",
        25,
    )?;
    annotated_tag(
        git,
        &root,
        "v0.2.0",
        "RuTree 0.2 release",
        "Alice Smith",
        "alice@example.com",
        25,
    )?;

    // --- Bare origin + pushes ------------------------------------------
    let remote = root.parent().unwrap_or(Path::new(".")).join(format!(
        "{}-remote.git",
        root.file_name().and_then(|x| x.to_str()).unwrap_or("demo")
    ));
    if remote.exists() {
        fs::remove_dir_all(&remote)?;
    }
    let o = git.run(
        None,
        &[
            "init".into(),
            "--bare".into(),
            "-b".into(),
            "main".into(),
            remote.to_string_lossy().into_owned(),
        ],
    )?;
    if !o.status {
        return Err(GitError {
            message: o.output(),
        });
    }
    let r = git.add_remote(&root, "origin", &remote.to_string_lossy())?;
    if !r.ok {
        return Err(GitError { message: r.output });
    }
    let push_main = git.push(&root, Some("origin"), Some("main"), true, true, false)?;
    if !push_main.ok {
        return Err(GitError {
            message: push_main.output,
        });
    }
    let push_dev = git.push(&root, Some("origin"), Some("develop"), true, false, false)?;
    if !push_dev.ok {
        return Err(GitError {
            message: push_dev.output,
        });
    }

    // --- One local commit ahead of origin/main -------------------------
    write(
        &root,
        "src/main.rs",
        "mod ui;\n\nfn main() {\n    println!(\"RuTree demo ahead\");\n    ui::render_sidebar();\n    ui::render_diff_panel();\n}\n",
    )?;
    commit(
        git,
        &root,
        &[
            "Local work after release",
            "Record the release follow-up work in the entry point.",
        ],
        "Alice Smith",
        "alice@example.com",
        26,
    )?;

    // --- A stash record -------------------------------------------------
    write(
        &root,
        "src/ui.rs",
        "pub fn render_sidebar() {\n    // 书签与分支树\n    println!(\"sidebar\");\n}\n\npub fn render_toolbar() {\n    println!(\"toolbar\");\n}\n\npub fn render_diff_panel() {\n    println!(\"diff panel preview\");\n}\n\npub fn render_status_bar() {\n    println!(\"status\");\n}\n",
    )?;
    let stashed = git.stash_push(&root, "demo stash", false)?;
    if !stashed.ok {
        return Err(GitError {
            message: stashed.output,
        });
    }

    // --- Uncommitted worktree changes for the File Status page ---------
    write(
        &root,
        "src/staged_one.rs",
        "pub fn staged_one() {\n    println!(\"staged one\");\n}\n",
    )?;
    write(
        &root,
        "src/staged_two.rs",
        "pub fn staged_two() -> &'static str {\n    \"staged two\"\n}\n",
    )?;
    let staged = git.stage(
        &root,
        &["src/staged_one.rs".into(), "src/staged_two.rs".into()],
    )?;
    if !staged.ok {
        return Err(GitError {
            message: staged.output,
        });
    }
    write(
        &root,
        "src/main.rs",
        "mod ui;\n\nfn main() {\n    println!(\"RuTree demo with local edits\");\n    ui::render_sidebar();\n    ui::render_diff_panel();\n}\n",
    )?;
    write(
        &root,
        "README.md",
        "# RuTree\n\nRuTree 是一个使用 Rust 与 GPUI 构建的 Git 图形客户端，界面风格致敬 SourceTree。\n\n## 功能\n\n- 彩色提交图与历史浏览\n- 文件状态页暂存、取消暂存与提交\n- 分支、标签、远程与储藏管理\n- 统一 Diff 查看器与自动换行\n\n## 本地开发\n\n```powershell\ncargo run -p rt-app -- --demo\n```\n",
    )?;
    write(
        &root,
        "scratch.txt",
        "这个文件尚未被 Git 跟踪，可用于演示暂存与删除。\n第二行：untracked scratch file。\n",
    )?;
    Ok(root)
}

fn write(root: &Path, rel: &str, s: &str) -> GitResult<()> {
    let p = root.join(rel);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?
    }
    fs::write(p, s)?;
    Ok(())
}

fn demo_date(day: i64) -> String {
    format!("2024-01-{:02}T12:00:00+0000", day.clamp(1, 28))
}

fn commit(
    git: &Git,
    root: &Path,
    messages: &[&str],
    name: &str,
    email: &str,
    day: i64,
) -> GitResult<()> {
    let date = demo_date(day);
    let user = format!("user.name={name}");
    let mail = format!("user.email={email}");
    let add = vec![
        "-c".into(),
        user.clone(),
        "-c".into(),
        mail.clone(),
        "add".into(),
        "-A".into(),
    ];
    let o = git.run_env(Some(root), &add, &[])?;
    if !o.status {
        return Err(GitError {
            message: o.output(),
        });
    }
    let mut args: Vec<String> = vec![
        "-c".into(),
        user,
        "-c".into(),
        mail,
        "-c".into(),
        "commit.gpgsign=false".into(),
        "commit".into(),
    ];
    for m in messages {
        args.push("-m".into());
        args.push((*m).to_string());
    }
    let o = git.run_env(
        Some(root),
        &args,
        &[
            ("GIT_AUTHOR_DATE", date.as_str()),
            ("GIT_COMMITTER_DATE", date.as_str()),
        ],
    )?;
    if !o.status {
        return Err(GitError {
            message: o.output(),
        });
    }
    Ok(())
}

fn annotated_tag(
    git: &Git,
    root: &Path,
    name: &str,
    message: &str,
    tagger: &str,
    email: &str,
    day: i64,
) -> GitResult<()> {
    let date = demo_date(day);
    let args: Vec<String> = vec![
        "-c".into(),
        format!("user.name={tagger}"),
        "-c".into(),
        format!("user.email={email}"),
        "tag".into(),
        "-a".into(),
        "-m".into(),
        message.into(),
        name.into(),
    ];
    let o = git.run_env(Some(root), &args, &[("GIT_COMMITTER_DATE", date.as_str())])?;
    if !o.status {
        return Err(GitError {
            message: o.output(),
        });
    }
    Ok(())
}

fn merge(
    git: &Git,
    root: &Path,
    branch: &str,
    message: &str,
    name: &str,
    email: &str,
    day: i64,
) -> GitResult<()> {
    let date = demo_date(day);
    let args: Vec<String> = vec![
        "-c".into(),
        format!("user.name={name}"),
        "-c".into(),
        format!("user.email={email}"),
        "merge".into(),
        "--no-ff".into(),
        "-m".into(),
        message.into(),
        branch.into(),
    ];
    let o = git.run_env(
        Some(root),
        &args,
        &[
            ("GIT_AUTHOR_DATE", date.as_str()),
            ("GIT_COMMITTER_DATE", date.as_str()),
        ],
    )?;
    if !o.status {
        return Err(GitError {
            message: o.output(),
        });
    }
    Ok(())
}
