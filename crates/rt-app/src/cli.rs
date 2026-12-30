use crate::model::Dialog;
use rt_core::TabKind;
use std::path::PathBuf;

pub const PAGES:&str="welcome history file-status branches tags remotes stashes search settings about shortcuts add-repo clone new-repo create-branch merge rebase stash tag push pull fetch reset confirm-discard";
pub const HELP: &str = r#"用法  rutree [--data-dir DIR] [--repo PATH] [--demo] [--demo-view PAGE]

  --data-dir DIR    配置目录，默认为 %APPDATA%\RuTree
  --repo PATH       打开本地 Git 仓库并添加到书签
  --demo            在独立目录创建本机演示仓库
  --demo-view PAGE  指定演示标签或对话框，自动启用 --demo
  --help, -h        显示帮助
  --version, -V     显示版本"#;

#[derive(Default, Debug)]
pub struct Args {
    pub dir: Option<PathBuf>,
    pub repo: Option<PathBuf>,
    pub demo: bool,
    pub page: Option<Page>,
    pub help: bool,
    pub version: bool,
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Tab(TabKind),
    Modal(Dialog),
}
impl Page {
    fn parse(s: &str) -> Result<Self, String> {
        use Page::*;
        use TabKind::*;
        Ok(match s {
            "welcome" => Welcome,
            "history" => Tab(History),
            "file-status" => Tab(FileStatus),
            "branches" => Tab(Branches),
            "tags" => Tab(Tags),
            "remotes" => Tab(Remotes),
            "stashes" => Tab(Stashes),
            "search" => Tab(Search),
            "settings" => Modal(Dialog::Settings),
            "about" => Modal(Dialog::About),
            "shortcuts" => Modal(Dialog::Shortcuts),
            "add-repo" => Modal(Dialog::Add),
            "clone" => Modal(Dialog::Clone),
            "new-repo" => Modal(Dialog::Init),
            "create-branch" => Modal(Dialog::Branch),
            "merge" => Modal(Dialog::Merge),
            "rebase" => Modal(Dialog::Rebase),
            "stash" => Modal(Dialog::Stash),
            "tag" => Modal(Dialog::Tag),
            "push" => Modal(Dialog::Push),
            "pull" => Modal(Dialog::Pull),
            "fetch" => Modal(Dialog::Fetch),
            "reset" => Modal(Dialog::Reset),
            "confirm-discard" => Modal(Dialog::Confirm),
            _ => return Err(format!("未知演示页面 {s}，可用页面为 {PAGES}")),
        })
    }
}
impl Args {
    pub fn parse(values: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut args = Self::default();
        let mut it = values.into_iter();
        while let Some(flag) = it.next() {
            let mut value = || {
                it.next()
                    .filter(|s| !s.starts_with('-') && !s.trim().is_empty())
                    .ok_or_else(|| format!("{flag} 缺少参数值"))
            };
            match flag.as_str() {
                "--help" | "-h" => args.help = true,
                "--version" | "-V" => args.version = true,
                "--data-dir" => args.dir = Some(value()?.into()),
                "--repo" => args.repo = Some(value()?.into()),
                "--demo" => args.demo = true,
                "--demo-view" => {
                    args.demo = true;
                    args.page = Some(Page::parse(&value()?)?);
                }
                _ => return Err(format!("未知参数 {flag}，使用 --help 查看帮助")),
            }
        }
        if args.demo && args.dir.is_none() {
            args.dir =
                Some(std::env::temp_dir().join(format!("rutree-demo-{}", std::process::id())));
        }
        Ok(args)
    }
}
