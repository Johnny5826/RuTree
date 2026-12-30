//! Typed mutations. Only rt-core executes Git; paths are never shell fragments.
use crate::{app::AppView, model::*};
use gpui::Context;
use rt_core::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub enum Operation {
    Stage(String, bool),
    StageMany(Vec<String>, bool),
    StageAll(bool),
    Discard(Vec<String>),
    DeleteUntracked(String),
    Commit(String, bool, bool),
    Branch(String, Option<String>, bool),
    Rename(String, String),
    DeleteBranch(String, bool),
    Checkout(String, bool),
    Detach(String),
    Merge(String, bool),
    Rebase(String),
    Pick(String),
    Abort(RepoState),
    Continue(RepoState),
    Reset(String, ResetMode),
    Tag(String, Option<String>, Option<String>),
    DeleteTag(String),
    Stash(String, bool),
    Apply(usize),
    Pop(usize),
    Drop(usize),
    Remote(String, String, bool),
    RemoveRemote(String),
    Fetch(Option<String>, bool),
    Pull(String, String, bool),
    Push(String, String, [bool; 3]),
    PushAfterCommit(String, String),
}
impl Operation {
    pub fn run(&self, git: &Git, path: &Path) -> GitResult<OpOutcome> {
        use Operation::*;
        match self {
            Stage(p, true) => git.stage(path, std::slice::from_ref(p)),
            Stage(p, false) => git.unstage(path, std::slice::from_ref(p)),
            StageMany(paths, true) => git.stage(path, paths),
            StageMany(paths, false) => git.unstage(path, paths),
            StageAll(true) => git.stage_all(path),
            StageAll(false) => git.unstage_all(path),
            Discard(paths) => git.discard_tracked(path, paths),
            DeleteUntracked(p) => git.delete_untracked(path, std::slice::from_ref(p)),
            Commit(msg, amend, all) => git.commit(path, msg, *amend, *all),
            Branch(n, start, checkout) => git.create_branch(path, n, start.as_deref(), *checkout),
            Rename(old, new) => git.rename_branch(path, old, new),
            DeleteBranch(n, force) => git.delete_branch(path, n, *force),
            Checkout(name, true) => git.checkout_remote(path, name, None),
            Checkout(name, false) => git.checkout_branch(path, name),
            Detach(id) => git.checkout_commit(path, id),
            Merge(target, no_ff) => git.merge(path, target, *no_ff),
            Rebase(target) => git.rebase(path, target),
            Pick(id) => git.cherry_pick(path, id),
            Abort(RepoState::Merging) => git.merge_abort(path),
            Abort(RepoState::Rebasing) => git.rebase_abort(path),
            Abort(RepoState::CherryPicking) => git.cherry_pick_abort(path),
            Continue(RepoState::Rebasing) => git.rebase_continue(path),
            Continue(RepoState::CherryPicking) => git.cherry_pick_continue(path),
            Continue(_) | Abort(_) => Err(GitError {
                message: "没有可执行的操作".into(),
            }),
            Reset(target, mode) => git.reset(path, target, *mode),
            Tag(n, msg, target) => git.tag(path, n, msg.as_deref(), target.as_deref()),
            DeleteTag(n) => git.delete_tag(path, n),
            Stash(msg, all) => git.stash_push(path, msg, *all),
            Apply(i) => git.stash_apply(path, *i),
            Pop(i) => git.stash_pop(path, *i),
            Drop(i) => git.stash_drop(path, *i),
            Remote(n, url, true) => git.set_remote_url(path, n, url),
            Remote(n, url, false) => git.add_remote(path, n, url),
            RemoveRemote(n) => git.remove_remote(path, n),
            Fetch(n, prune) => git.fetch(path, n.as_deref(), *prune),
            Pull(n, b, rebase) => git.pull(path, Some(n), Some(b), *rebase),
            Push(n, b, checks) => git.push(path, Some(n), Some(b), checks[0], checks[1], checks[2]),
            PushAfterCommit(n, b) => git.push(path, Some(n), Some(b), false, false, false),
        }
    }
    fn busy(&self) -> &'static str {
        use Operation::*;
        match self {
            Push(..) | PushAfterCommit(..) => "正在推送…",
            Pull(..) => "正在拉取…",
            Fetch(..) => "正在获取…",
            Commit(..) => "正在提交…",
            Rebase(_) => "正在变基…",
            Merge(..) => "正在合并…",
            Checkout(..) | Detach(_) => "正在检出…",
            Stage(_, true) | StageMany(_, true) | StageAll(true) => "正在暂存…",
            Stage(_, false) | StageMany(_, false) | StageAll(false) => "正在取消暂存…",
            _ => "正在执行 Git 操作…",
        }
    }
    fn moves_head(&self) -> bool {
        use Operation::*;
        matches!(
            self,
            Commit(..)
                | Merge(..)
                | Rebase(_)
                | Pick(_)
                | Reset(..)
                | Checkout(..)
                | Detach(_)
                | Branch(_, _, true)
                | Pull(..)
                | Continue(_)
                | Abort(_)
                | PushAfterCommit(..)
        )
    }
    fn on_error_show_changes(&self) -> bool {
        matches!(
            self,
            Self::Merge(..)
                | Self::Rebase(_)
                | Self::Pick(_)
                | Self::Pull(..)
                | Self::Continue(_)
                | Self::Commit(..)
        )
    }
}
pub fn unmerged(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("not fully merged") || m.contains("not merged") || m.contains("未完全合并")
}
impl AppView {
    pub fn perform(&mut self, op: Operation, cx: &mut Context<Self>) {
        let Some(path) = self.m.path().map(PathBuf::from) else {
            return;
        };
        if self.m.busy.is_some() {
            return;
        }
        self.m.busy = Some(op.busy());
        self.work_options_open = false;
        self.m.form.error.clear();
        self.m.failure.clear();
        self.next_focus = Some(None);
        let git = self.m.git.clone();
        self.background(cx,move||{
            let res=op.run(&git,&path);
            let head=if matches!(op,Operation::Commit(..))&&res.as_ref().is_ok_and(|x|x.ok){
                git.repo_info(&path).ok().map(|r|r.head_short)
            }else{None};
            (op,res,head)
        },|v,(op,res,head),cx|{
            v.m.busy=None;
            let out=res.unwrap_or_else(|e|OpOutcome{summary:e.to_string(),..Default::default()});
            let detail=if out.output.is_empty()||out.output.trim()==out.summary.trim(){out.summary.clone()}
                else{format!("{}\n{}",out.summary,out.output)};
            if !out.ok{
                if let Operation::DeleteBranch(name,false)=&op{
                    if unmerged(&detail){
                        v.confirm("强制删除分支？",format!("分支 {name} 尚未完全合并。强制删除后，其中的提交可能无法找回。"),"强制删除",Operation::DeleteBranch(name.clone(),true),cx);
                        return
                    }
                }
                let msg=if detail.trim().is_empty(){"Git 操作失败".to_owned()}else{short_error(&detail)};
                v.toast(&msg,true,cx);
                if op.on_error_show_changes()||!out.conflicts.is_empty(){
                    v.close_form();v.m.failure=msg;
                    v.m.config.ui.active_tab=TabKind::FileStatus;v.changed(cx);v.refresh(false,cx)
                }else if v.m.form.kind.is_some()&&v.m.form.kind!=Some(Dialog::Confirm){
                    v.m.form.error=msg;v.next_focus=Some(v.form_fields().first().copied())
                }else{v.close_form();v.refresh(matches!(op, Operation::PushAfterCommit(..)), cx)}
                return
            }
            let mut msg=if out.summary.is_empty(){"操作完成".to_owned()}else{out.summary};
            let mut chain_push: Option<(String, String)> = None;
            match op{
                Operation::Commit(..)=>{
                    v.set(Field::Title,"",cx);v.set(Field::Body,"",cx);
                    v.m.amend=false;v.m.stage_all=false;
                    v.m.config.ui.active_tab=TabKind::History;v.changed(cx);
                    if let Some(hash)=head{msg=format!("已提交 {hash}")}
                    if v.m.push_after_commit {
                        v.m.push_after_commit=false;
                        if let Some(repo)=&v.m.repo {
                            if let (Some(remote), Some(branch)) = (
                                repo.info.default_remote.clone(),
                                repo.info.current_branch.clone(),
                            ) {
                                chain_push = Some((remote, branch));
                            }
                        }
                    }
                }
                Operation::Push(..) | Operation::PushAfterCommit(..)=>msg=short_error(&detail),
                Operation::Fetch(..)=>msg="获取完成".into(),
                Operation::Rename(_,ref new)=>v.m.selected.branch=format!("refs/heads/{new}"),
                _=>{}
            }
            if let Some((remote, branch)) = chain_push {
                v.close_form();
                v.toast(format!("{msg}，正在推送…"), false, cx);
                v.perform(Operation::PushAfterCommit(remote, branch), cx);
                return;
            }
            v.close_form();v.toast(msg,false,cx);v.refresh(op.moves_head(),cx)
        });
        cx.notify()
    }
    pub fn confirm(
        &mut self,
        title: impl Into<String>,
        note: String,
        ok: &'static str,
        action: Operation,
        cx: &mut Context<Self>,
    ) {
        self.show(Dialog::Confirm, cx);
        self.m.form.confirm = Some(Confirmation {
            title: title.into(),
            note,
            ok,
            action,
        })
    }
    pub fn discard(&mut self, all: bool, always_ask: bool, cx: &mut Context<Self>) {
        let Some(r) = self.m.repo.as_ref() else {
            return;
        };
        let (action, note, delete) = if all {
            let paths = r
                .status
                .unstaged
                .iter()
                .map(|f| f.path.clone())
                .collect::<Vec<_>>();
            if paths.is_empty() {
                return;
            }
            let text = paths.iter().take(3).cloned().collect::<Vec<_>>().join("、");
            let note = format!(
                "确定将 {text} 等 {} 个已跟踪文件恢复到 HEAD？这些文件的暂存和未暂存更改都会丢失。",
                paths.len()
            );
            (Operation::Discard(paths), note, false)
        } else if let Some(f) = &self.m.working.file {
            if f.staged || f.status == FileStatus::Conflicted {
                return;
            }
            if f.status == FileStatus::Untracked {
                (
                    Operation::DeleteUntracked(f.path.clone()),
                    format!("确定永久删除未跟踪文件 {}？此操作无法撤销。", f.path),
                    true,
                )
            } else {
                (
                    Operation::Discard(vec![f.path.clone()]),
                    format!(
                        "确定丢弃 {} 的更改？此文件的暂存和未暂存内容都会恢复到 HEAD。",
                        f.path
                    ),
                    false,
                )
            }
        } else {
            return;
        };
        // Permanently deleting an untracked file is irreversible, so it always
        // asks for confirmation; the preference only covers tracked discards.
        if self.m.config.ui.confirm_discard || always_ask || delete {
            self.confirm(
                if delete {
                    "删除未跟踪文件？"
                } else {
                    "丢弃更改？"
                },
                note,
                if delete { "删除" } else { "丢弃" },
                action,
                cx,
            )
        } else {
            self.perform(action, cx)
        }
    }
}
