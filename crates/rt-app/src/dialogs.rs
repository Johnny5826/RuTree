use crate::{
    app::AppView,
    forms::targets,
    icons::{icon, logo, Icon},
    model::{branch_title, ref_title, Command, Dialog, Field},
    theme::Palette as P,
    widgets::{StyleKind::*, *},
};
use gpui::{prelude::*, *};
use rt_core::{LogScope, ResetMode, SshClientKind, ThemeKind, APP_VERSION};

pub fn labels(kind: Dialog) -> (&'static str, &'static str) {
    use Dialog::*;
    match kind {
        Add => ("添加仓库", "添加"),
        Clone => ("克隆仓库", "克隆"),
        Init => ("新建仓库", "创建"),
        Branch => ("新建分支", "创建分支"),
        Merge => ("合并", "合并"),
        Rebase => ("变基", "开始变基"),
        Stash => ("储藏更改", "储藏"),
        Tag => ("新建标签", "创建标签"),
        Push => ("推送", "推送"),
        Pull => ("拉取", "拉取"),
        Fetch => ("获取", "获取"),
        Reset => ("重置到提交", "重置"),
        Settings => ("设置", "保存"),
        About => ("关于 RuTree", "关闭"),
        Shortcuts => ("快捷键一览", "关闭"),
        Confirm => ("确认操作", "确认"),
        AddRemote => ("添加远程", "添加"),
        EditRemote => ("编辑远程", "保存"),
        Rename => ("重命名分支", "重命名"),
    }
}
fn readonly(label: &'static str, value: String) -> Div {
    col().gap(px(4.)).child(small(label)).child(
        row()
            .h(px(30.))
            .px(px(8.))
            .bg(P::header())
            .border_1()
            .border_color(P::border())
            .rounded(px(3.))
            .child(text(value)),
    )
}
fn radio(on: bool) -> Div {
    row()
        .justify_center()
        .size(px(14.))
        .rounded_full()
        .border_1()
        .flex_none()
        .border_color(if on { P::accent() } else { P::strong() })
        .when(on, |d| d.child(dot(P::accent(), 8.)))
}
impl AppView {
    fn form_input(&self, i: usize, label: &'static str, browse: bool, cx: &Context<Self>) -> Div {
        let settings = self.m.form.kind == Some(Dialog::Settings);
        let is_git = settings && i == 1;
        let exe = settings && matches!(i, 1 | 4 | 7);
        let mut line = row()
            .gap(px(7.))
            .child(space().child(self.field(Field::Form(i))));
        if browse {
            line = line.child(button(
                ("browse", i),
                "浏览…",
                Normal,
                self.m.busy.is_none(),
                cx,
                move |v, _, cx| v.browse(i, exe, cx),
            ))
        }
        if is_git {
            line = line.child(button(
                "git-test",
                "测试",
                Normal,
                self.m.busy.is_none(),
                cx,
                |v, _, cx| v.test_git(false, cx),
            ))
        }
        col()
            .gap(px(4.))
            .flex_none()
            .child(small(label))
            .child(line)
    }
    fn file_input(&self, i: usize, label: &'static str, cx: &Context<Self>) -> Div {
        col().gap(px(4.)).flex_none().child(small(label)).child(
            row()
                .gap(px(7.))
                .child(space().child(self.field(Field::Form(i))))
                .child(button(
                    ("browse-file", i),
                    "浏览…",
                    Normal,
                    self.m.busy.is_none(),
                    cx,
                    move |v, _, cx| v.browse_file(i, cx),
                )),
        )
    }
    fn ssh_keys_row(&self, cx: &Context<Self>) -> Div {
        let local = &self.m.form.local_ssh;
        if local.keys.is_empty() {
            return row().flex_none().child(small(
                "本机 ~/.ssh 未发现私钥文件；仍会尝试 OpenSSH Agent 与 ~/.ssh/config 中的 IdentityFile。",
            ));
        }
        let current = self.value(Field::Form(5), cx);
        let mut chips = row().gap(px(6.)).flex_none();
        for (i, key) in local.keys.iter().take(5).enumerate() {
            let name = key
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let path = key.to_string_lossy().into_owned();
            let selected = current.eq_ignore_ascii_case(&path);
            let chip = row()
                .h(px(22.))
                .px(px(7.))
                .rounded(px(3.))
                .border_1()
                .border_color(if selected { P::accent() } else { P::border() })
                .bg(if selected { P::soft() } else { P::content() })
                .child(small(name).text_color(if selected { P::accent() } else { P::text() }));
            chips = chips.child(action(
                ("ssh-key", i),
                chip,
                self.m.busy.is_none(),
                cx,
                move |v, _, cx| {
                    v.set(Field::Form(5), path.clone(), cx);
                    v.m.form.error.clear();
                    v.m.form.info.clear();
                    v.next_focus = Some(Some(Field::Form(5)));
                },
            ));
        }
        row()
            .flex_none()
            .gap(px(8.))
            .child(small("本机检测到密钥").flex_none())
            .child(chips)
            .when(local.keys.len() > 1, |d| {
                d.child(small("点击切换").flex_none())
            })
    }
    fn option(&self, i: usize, label: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        check(
            ("option", i),
            label,
            self.m.form.checks[i],
            self.m.busy.is_none(),
            cx,
            move |v, _, _| v.m.form.checks[i] = !v.m.form.checks[i],
        )
    }
    fn choose_target(&self, cx: &Context<Self>) -> Div {
        let mut list = col()
            .id("merge-list")
            .h(px(188.))
            .flex_none()
            .overflow_y_scroll()
            .border_1()
            .border_color(P::border())
            .rounded(px(3.));
        if let Some(r) = &self.m.repo {
            let options = targets(r);
            if options.is_empty() {
                list = list.child(empty("没有可用的分支或标签"))
            }
            for (i, (key, label)) in options.into_iter().enumerate() {
                let selected = self.m.form.target == key;
                list = list.child(action(
                    ("target", i),
                    selectable(selected, 27.)
                        .child(radio(selected))
                        .child(text(label)),
                    true,
                    cx,
                    move |v, _, _| v.m.form.target = key.clone(),
                ))
            }
        }
        col()
            .gap(px(5.))
            .child(small("选择目标分支或标签"))
            .child(list)
    }
    fn remote_picker(&self, all: bool, cx: &Context<Self>) -> Div {
        let current = &self.m.form.target;
        let name = if current.is_empty() {
            if all {
                "所有远程"
            } else {
                "尚未配置远程"
            }
        } else {
            current.as_str()
        };
        let mut base = col().gap(px(4.)).child(small("远程仓库")).child(action(
            "remote-picker",
            row()
                .h(px(30.))
                .px(px(8.))
                .border_1()
                .border_color(P::strong())
                .rounded(px(3.))
                .child(text(name.to_owned()))
                .child(space())
                .child("▾"),
            true,
            cx,
            |v, _, _| v.m.form.dropdown = !v.m.form.dropdown,
        ));
        if self.m.form.dropdown {
            let mut list = col()
                .max_h(px(105.))
                .id("remote-options")
                .overflow_y_scroll()
                .border_1()
                .border_color(P::border());
            let mut names = Vec::new();
            if all {
                names.push(String::new())
            }
            if let Some(r) = &self.m.repo {
                names.extend(r.remotes.iter().map(|r| r.name.clone()))
            }
            for (i, key) in names.into_iter().enumerate() {
                let label = if key.is_empty() {
                    "所有远程".into()
                } else {
                    key.clone()
                };
                list = list.child(action(
                    ("remote-option", i),
                    selectable(&key == current, 25.).child(text(label)),
                    true,
                    cx,
                    move |v, _, _| {
                        v.m.form.target = key.clone();
                        v.m.form.dropdown = false;
                        v.m.form.error.clear()
                    },
                ))
            }
            base = base.child(list)
        }
        base
    }
    fn about(&self) -> Div {
        col()
            .items_center()
            .justify_center()
            .gap(px(9.))
            .py(px(14.))
            .child(logo(64.))
            .child(
                bold(format!("RuTree  {APP_VERSION}"))
                    .text_size(px(21.))
                    .line_height(px(30.)),
            )
            .child(text("Rust + GPUI 构建的 Git 图形客户端"))
            .child(small(format!("Git {}  ·  MIT 许可证", self.m.version)))
            .child(small("感谢 Git、GPUI 和开源社区。"))
    }
    fn shortcuts(&self) -> Div {
        let mut body = col().child(header().child("操作").child(space()).child("快捷键"));
        for (label, key) in [
            ("刷新仓库", "F5"),
            ("添加仓库", "Ctrl+O"),
            ("克隆仓库", "Ctrl+Shift+O"),
            ("新建仓库", "Ctrl+N"),
            ("新建分支", "Ctrl+B"),
            ("打开设置", "Ctrl+,"),
            ("切换标签页（历史至搜索）", "Ctrl+1 … Ctrl+7"),
            ("聚焦筛选或搜索", "Ctrl+F"),
            ("提交更改", "Ctrl+Enter"),
            ("选择上一条或下一条提交", "↑ / ↓"),
            ("切换表单字段", "Tab / Shift+Tab"),
            ("提交表单或执行搜索", "Enter"),
            ("关闭浮层或清除筛选", "Esc"),
            ("退出 RuTree", "Ctrl+Q"),
        ] {
            body = body.child(
                row()
                    .h(px(26.))
                    .flex_none()
                    .px(px(9.))
                    .border_b_1()
                    .border_color(P::border())
                    .child(text(label))
                    .child(space())
                    .child(code(key)),
            )
        }
        body
    }
    fn settings(&self, cx: &Context<Self>) -> Div {
        let draft = &self.m.form.prefs;
        let section = self.m.form.section;
        let mut nav = col()
            .h_full()
            .w(px(143.))
            .flex_none()
            .bg(P::sidebar())
            .border_r_1()
            .border_color(P::border())
            .py(px(10.));
        for (i, (glyph, name)) in [
            (Icon::Settings, "常规"),
            (Icon::Files, "外观"),
            (Icon::Branch, "Git"),
            (Icon::Cloud, "SSH"),
            (Icon::Tree, "关于"),
        ]
        .into_iter()
        .enumerate()
        {
            let active = section == i;
            nav = nav.child(action(
                ("settings-page", i),
                selectable(active, 34.)
                    .gap(px(9.))
                    .pl(px(15.))
                    .child(icon(
                        glyph,
                        16.,
                        if active { P::accent() } else { P::secondary() },
                    ))
                    .child(text(name)),
                true,
                cx,
                move |v, _, _| {
                    v.m.form.section = i;
                    v.m.form.error.clear();
                    v.m.form.info.clear();
                    v.next_focus = Some(v.form_fields().first().copied())
                },
            ))
        }
        let mut body = col()
            .id("settings-body")
            .flex_1()
            .overflow_y_scroll()
            .p(px(20.))
            .gap(px(15.));
        match section {
            0 => {
                body = body
                    .child(bold("常规设置"))
                    .child(self.form_input(0, "默认克隆目录", true, cx))
                    .child(small("搜索默认范围"));
                let mut scopes = row().gap(px(25.));
                for (i, (scope, name)) in
                    [(LogScope::All, "所有分支"), (LogScope::Current, "当前分支")]
                        .into_iter()
                        .enumerate()
                {
                    scopes = scopes.child(action(
                        ("pref-scope", i),
                        row()
                            .gap(px(6.))
                            .child(radio(draft.log_scope == scope))
                            .child(name),
                        true,
                        cx,
                        move |v, _, _| v.m.form.prefs.log_scope = scope,
                    ))
                }
                body = body.child(scopes).child(line()).child(check(
                    "ask",
                    "丢弃已跟踪更改前确认（未跟踪文件删除始终确认）",
                    draft.confirm_discard,
                    true,
                    cx,
                    |v, _, _| v.m.form.prefs.confirm_discard = !v.m.form.prefs.confirm_discard,
                ))
            }
            1 => {
                let mut cards = row().gap(px(15.));
                for (i, (kind, name)) in [
                    (ThemeKind::Light, "浅色"),
                    (ThemeKind::Dark, "深色"),
                    (ThemeKind::System, "跟随系统"),
                ]
                .into_iter()
                .enumerate()
                {
                    let [side, bg, selection] = P::preview(kind);
                    let chosen = draft.theme == kind;
                    let preview = col()
                        .flex_1()
                        .rounded(px(4.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(if chosen { P::accent() } else { P::border() })
                        .child(
                            row()
                                .h(px(78.))
                                .bg(bg)
                                .child(
                                    col()
                                        .w(px(55.))
                                        .h_full()
                                        .bg(side)
                                        .pt(px(18.))
                                        .child(div().h(px(13.)).bg(selection)),
                                )
                                .child(
                                    col()
                                        .flex_1()
                                        .gap(px(6.))
                                        .px(px(12.))
                                        .child(div().w(relative(0.76)).h(px(6.)).bg(P::accent()))
                                        .child(div().h(px(5.)).bg(selection))
                                        .child(div().h(px(5.)).bg(selection)),
                                ),
                        )
                        .child(row().gap(px(6.)).p(px(9.)).child(radio(chosen)).child(name));
                    cards = cards.child(action(("theme", i), preview, true, cx, move |v, _, _| {
                        v.m.form.prefs.theme = kind
                    }))
                }
                body = body
                    .child(bold("界面主题"))
                    .child(cards)
                    .child(line())
                    .child(check(
                        "pref-graph",
                        "显示提交图",
                        draft.show_graph,
                        true,
                        cx,
                        |v, _, _| v.m.form.prefs.show_graph = !v.m.form.prefs.show_graph,
                    ))
                    .child(check(
                        "pref-wrap",
                        "Diff 自动换行",
                        draft.diff_wrap,
                        true,
                        cx,
                        |v, _, _| v.m.form.prefs.diff_wrap = !v.m.form.prefs.diff_wrap,
                    ))
            }
            2 => {
                body = body
                    .child(bold("Git 环境"))
                    .child(self.form_input(1, "Git 可执行文件路径", true, cx))
                    .child(note(if self.m.form.info.is_empty() {
                        format!(
                            "Git {}  ·  {}",
                            self.m.version,
                            self.m.git.program().display()
                        )
                    } else {
                        self.m.form.info.clone()
                    }))
                    .child(self.form_input(2, "默认用户名称", false, cx))
                    .child(self.form_input(3, "默认电子邮箱", false, cx))
                    .child(note(
                        "新建仓库时写入该仓库的 user.name / user.email；现有仓库与全局 Git 配置保持不变。",
                    ))
            }
            3 => {
                let ssh = &self.m.form.ssh;
                let open = ssh.client == SshClientKind::OpenSsh;
                let mut clients = row().gap(px(25.));
                for (i, (kind, name)) in [
                    (SshClientKind::OpenSsh, "OpenSSH"),
                    (SshClientKind::Plink, "PuTTY / Plink"),
                ]
                .into_iter()
                .enumerate()
                {
                    clients = clients.child(action(
                        ("ssh-client", i),
                        row()
                            .gap(px(6.))
                            .child(radio(ssh.client == kind))
                            .child(name),
                        true,
                        cx,
                        move |v, _, _| {
                            v.m.form.ssh.client = kind;
                            v.m.form.error.clear();
                            v.m.form.info.clear();
                            v.next_focus = Some(v.form_fields().first().copied());
                        },
                    ))
                }
                body = body
                    .gap(px(8.))
                    .child(bold("SSH 设置").flex_none())
                    .child(
                        row()
                            .flex_none()
                            .gap(px(16.))
                            .child(small("SSH 客户端").flex_none())
                            .child(clients),
                    );
                if open {
                    body = body
                        .child(self.form_input(
                            4,
                            "OpenSSH 可执行文件（留空自动检测 ssh.exe）",
                            true,
                            cx,
                        ))
                        .child(self.file_input(5, "私钥文件（可选，-i）", cx))
                        .child(self.ssh_keys_row(cx))
                        .child(self.file_input(
                            6,
                            "SSH 配置文件（可选，-F；默认 ~/.ssh/config）",
                            cx,
                        ))
                        .child(check(
                            ("ssh-agent", 0usize),
                            "使用 SSH Agent（OpenSSH Agent / 系统 ssh-agent）",
                            ssh.use_agent,
                            self.m.busy.is_none(),
                            cx,
                            |v, _, _| v.m.form.ssh.use_agent = !v.m.form.ssh.use_agent,
                        ))
                        .child(check(
                            ("ssh-accept", 0usize),
                            "首次连接自动接受主机密钥 (StrictHostKeyChecking=accept-new)",
                            ssh.accept_new_host,
                            self.m.busy.is_none(),
                            cx,
                            |v, _, _| {
                                v.m.form.ssh.accept_new_host = !v.m.form.ssh.accept_new_host
                            },
                        ));
                } else {
                    body = body
                        .child(self.form_input(
                            7,
                            "Plink 可执行文件（留空自动检测 plink.exe）",
                            true,
                            cx,
                        ))
                        .child(self.file_input(8, "PuTTY 私钥（.ppk，可选，-i）", cx));
                }
                body = body
                    .child(line().flex_none())
                    .child(
                        row().flex_none().child(button(
                            "ssh-test",
                            "测试 SSH",
                            Normal,
                            self.m.busy.is_none(),
                            cx,
                            |v, _, cx| v.test_ssh(cx),
                        )),
                    );
                let saved_error = !self.m.ssh_error.is_empty();
                let hint = if !self.m.form.info.is_empty() {
                    note(self.m.form.info.clone()).text_color(P::success())
                } else if saved_error {
                    note(format!("已保存的 SSH 配置无效：{}", self.m.ssh_error))
                        .text_color(P::error())
                } else {
                    let host = self.ssh_test_host();
                    note(match ssh.client {
                        SshClientKind::OpenSsh => format!(
                            "通过 GIT_SSH_COMMAND 调用 OpenSSH（BatchMode=yes）；「测试 SSH」会实际连接 git@{host} 验证认证，受口令保护的私钥请先加载到 ssh-agent。"
                        ),
                        SshClientKind::Plink => format!(
                            "通过 GIT_SSH_COMMAND 调用 PuTTY/Plink（-batch）；「测试 SSH」会实际连接 git@{host} 验证认证，请先在 Pageant 中加载 .ppk 或指定 .ppk 文件。"
                        ),
                    })
                };
                body = body.child(hint.flex_none());
            }
            _ => body = body.child(self.about()),
        }
        row()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .child(nav)
            .child(body)
    }
    fn content(&self, kind: Dialog, cx: &Context<Self>) -> Div {
        use Dialog::*;
        let form = &self.m.form;
        let repo = self.m.repo.as_ref();
        let base = col().gap(px(12.)).p(px(18.));
        match kind {
            Add => base
                .child(note("选择本地已有的 Git 仓库或工作区子目录"))
                .child(self.form_input(0, "仓库路径", true, cx)),
            Clone => base
                .child(self.form_input(0, "源 URL 或路径", false, cx))
                .child(self.form_input(1, "目标目录", true, cx))
                .child(self.option(0, "递归克隆子模块", cx)),
            Init => {
                let path = std::path::PathBuf::from(self.value(Field::Form(1), cx))
                    .join(self.value(Field::Form(0), cx));
                base.child(self.form_input(0, "仓库名称", false, cx))
                    .child(self.form_input(1, "父目录", true, cx))
                    .child(readonly("完整路径", path.to_string_lossy().into_owned()))
            }
            Branch => base
                .child(self.form_input(0, "分支名称", false, cx))
                .child(self.form_input(1, "起始点（HEAD、提交或分支）", false, cx))
                .child(self.option(0, "创建后立即检出", cx)),
            Merge | Rebase => {
                let branch = repo.map_or_else(String::new, |r| branch_title(&r.info));
                let count = repo.map_or(0, |r| r.status.change_count());
                base.child(bold(format!("当前分支  {branch}")))
                    .when(kind == Rebase, |d| {
                        d.child(note("将当前分支的提交重放到目标分支之上。"))
                    })
                    .child(self.choose_target(cx))
                    .when(kind == Merge, |d| {
                        d.child(self.option(0, "即使可以快进也创建合并提交 (--no-ff)", cx))
                    })
                    .when(count > 0, |d| {
                        d.child(
                            note(format!("工作区有 {count} 个未提交更改，操作可能失败。"))
                                .text_color(P::warning()),
                        )
                    })
            }
            Stash => base
                .child(self.form_input(0, "储藏说明（可选）", false, cx))
                .child(self.option(0, "包含未跟踪文件", cx)),
            Tag => base
                .child(self.form_input(0, "标签名", false, cx))
                .child(self.form_input(1, "说明（可选）", false, cx))
                .child(self.form_input(2, "目标提交", false, cx)),
            Fetch => base.child(self.remote_picker(true, cx)).child(self.option(
                0,
                "清理已失效的远程分支 (--prune)",
                cx,
            )),
            Push | Pull => {
                let mut body = base
                    .child(self.remote_picker(false, cx))
                    .child(self.form_input(
                        0,
                        if kind == Push {
                            "本地分支"
                        } else {
                            "远程分支"
                        },
                        false,
                        cx,
                    ));
                if kind == Push {
                    if let Some(r) = repo {
                        let b = self.value(Field::Form(0), cx);
                        body = body.child(
                            row()
                                .gap(px(9.))
                                .child(small(format!("{} → {}/{}", b, form.target, b)))
                                .when(r.info.upstream.is_some(), |d| {
                                    d.child(tracking(r.info.ahead, r.info.behind))
                                })
                                .when(r.info.upstream.is_none(), |d| d.child(small("未设置上游"))),
                        )
                    }
                    body.child(self.option(0, "设置上游 (-u)", cx))
                        .child(self.option(1, "推送标签", cx))
                        .child(
                            self.option(2, "强制推送 (--force-with-lease)", cx)
                                .text_color(P::error()),
                        )
                        .when(form.checks[2], |d| {
                            d.child(
                                note("强制推送可能改写远程历史，请确认目标分支。")
                                    .text_color(P::error()),
                            )
                        })
                } else {
                    body.child(self.option(0, "使用变基 (--rebase)", cx))
                }
            }
            Reset => {
                let mut body = base;
                if let Some(c) = self.m.commit() {
                    body = body.child(readonly(
                        "目标提交",
                        format!("{}   {}", c.short_id, c.summary),
                    ))
                }
                for (i, (mode, label)) in [
                    (ResetMode::Soft, "Soft　保留暂存区和工作区更改"),
                    (ResetMode::Mixed, "Mixed　取消暂存，保留工作区更改"),
                    (ResetMode::Hard, "Hard　丢弃所有未提交的已跟踪更改"),
                ]
                .into_iter()
                .enumerate()
                {
                    let on = form.mode == Some(mode);
                    body = body.child(action(
                        ("reset", i),
                        row().gap(px(7.)).child(radio(on)).child(
                            text(label).when(mode == ResetMode::Hard, |d| d.text_color(P::error())),
                        ),
                        true,
                        cx,
                        move |v, _, _| v.m.form.mode = Some(mode),
                    ))
                }
                body.when(form.mode == Some(ResetMode::Hard), |d| {
                    d.child(
                        note("危险操作。暂存区和工作区中已跟踪的修改将永久丢失。")
                            .text_color(P::error()),
                    )
                })
            }
            Settings => self.settings(cx),
            About => base.child(self.about()),
            Shortcuts => base.child(self.shortcuts()),
            Confirm => base.child(
                div().child(
                    form.confirm
                        .as_ref()
                        .map(|confirmation| confirmation.note.clone())
                        .unwrap_or_default(),
                ),
            ),
            AddRemote | EditRemote => {
                let base = if kind == AddRemote {
                    base.child(self.form_input(0, "远程名称", false, cx))
                } else {
                    base.child(readonly("远程名称", self.value(Field::Form(0), cx)))
                };
                base.child(self.form_input(1, "远程 URL", false, cx))
            }
            Rename => base
                .child(readonly("当前名称", ref_title(&form.target).to_owned()))
                .child(self.form_input(0, "新分支名称", false, cx)),
        }
    }
    pub fn dialog(&self, kind: Dialog, cx: &Context<Self>) -> Div {
        let form = &self.m.form;
        let (title, ok) = labels(kind);
        let title = form
            .confirm
            .as_ref()
            .map_or(title, |c| c.title.as_str())
            .to_owned();
        let ok = form.confirm.as_ref().map_or(ok, |c| c.ok);
        let large = kind == Dialog::Settings;
        let busy = self.m.busy.is_some();
        let danger = kind == Dialog::Confirm
            || kind == Dialog::Reset && form.mode == Some(ResetMode::Hard)
            || kind == Dialog::Push && form.checks[2];
        let mut footer = row()
            .h(px(54.))
            .flex_none()
            .justify_end()
            .gap(px(9.))
            .px(px(18.))
            .bg(P::toolbar())
            .border_t_1()
            .border_color(P::border());
        if !matches!(kind, Dialog::About | Dialog::Shortcuts) {
            footer = footer.child(
                self.btn("cancel", "取消", Normal, Command::Close, cx)
                    .min_w(px(78.)),
            )
        }
        footer = footer.child(
            self.btn(
                "submit",
                self.m.busy.unwrap_or(ok),
                if danger { Danger } else { Primary },
                Command::Submit,
                cx,
            )
            .min_w(px(84.)),
        );
        let mut panel = col()
            .relative()
            .w(px(if large { 720. } else { 490. }))
            .when(large, |d| d.h(px(560.)))
            .bg(P::content())
            .border_1()
            .border_color(P::strong())
            .rounded(px(6.))
            .shadow_lg()
            .overflow_hidden()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                bar(42.)
                    .px(px(16.))
                    .child(bold(title).text_size(px(14.)))
                    .child(space())
                    .child(self.tool("dismiss", Icon::Close, Command::Close, cx)),
            )
            .child(self.content(kind, cx));
        if !form.error.is_empty() {
            panel = panel.child(
                note(form.error.clone())
                    .text_color(P::error())
                    .px(px(18.))
                    .pb(px(12.))
                    .flex_none(),
            )
        }
        panel = panel
            .child(footer)
            .when(busy, |d| d.child(div().absolute().inset_0().occlude()));
        row()
            .absolute()
            .inset_0()
            .occlude()
            .justify_center()
            .bg(P::shade())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    if !danger && !busy {
                        v.close_form();
                        cx.notify()
                    }
                }),
            )
            .child(panel)
    }
}
