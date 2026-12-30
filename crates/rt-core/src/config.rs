use crate::model::*;
use crate::process::{canonical_path, Git, GitError, GitResult};
use crate::ssh::SshConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub group: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub theme: ThemeKind,
    pub show_sidebar: bool,
    pub sidebar_width: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub window_x: f32,
    pub window_y: f32,
    pub window_maximized: bool,
    pub history_split: f32,
    pub details_width: f32,
    pub log_scope: LogScope,
    pub diff_wrap: bool,
    pub show_graph: bool,
    pub active_tab: TabKind,
    pub confirm_discard: bool,
}
impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeKind::Light,
            show_sidebar: true,
            sidebar_width: 280.,
            window_width: 1440.,
            window_height: 900.,
            window_x: 0.,
            window_y: 0.,
            window_maximized: false,
            history_split: 0.46,
            details_width: 360.,
            log_scope: LogScope::Current,
            diff_wrap: false,
            show_graph: true,
            active_tab: TabKind::History,
            confirm_discard: true,
        }
    }
}
impl UiPrefs {
    pub fn clamp_values(&mut self) {
        self.sidebar_width = self.sidebar_width.clamp(200.0, 420.0);
        self.history_split = self.history_split.clamp(0.30, 0.75);
        self.details_width = self.details_width.clamp(260.0, 560.0);
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub bookmarks: Vec<Bookmark>,
    pub selected_repo: Option<PathBuf>,
    pub ui: UiPrefs,
    pub git_path: Option<String>,
    pub clone_dir: Option<PathBuf>,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    pub ssh: SshConfig,
}
pub fn config_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")))
            .join("RuTree")
    } else {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("RuTree")
    }
}
pub fn config_file(data_dir: Option<&Path>) -> PathBuf {
    data_dir
        .map(|p| p.join("config.json"))
        .unwrap_or_else(|| config_dir().join("config.json"))
}
pub fn load_config(data_dir: Option<&Path>) -> AppConfig {
    let p = config_file(data_dir);
    let Ok(s) = fs::read_to_string(&p) else {
        return AppConfig::default();
    };
    match serde_json::from_str::<AppConfig>(&s) {
        Ok(mut c) => {
            c.ui.clamp_values();
            c
        }
        Err(_) => {
            let bak = p.with_file_name("config.json.bak");
            let _ = fs::copy(&p, bak);
            AppConfig::default()
        }
    }
}
pub fn save_config(data_dir: Option<&Path>, config: &AppConfig) -> GitResult<()> {
    let p = config_file(data_dir);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?
    }
    let tmp = p.with_extension(format!(
        "json.tmp-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut normalized = config.clone();
    normalized.ui.clamp_values();
    let data = serde_json::to_vec_pretty(&normalized).map_err(|e| GitError {
        message: e.to_string(),
    })?;
    fs::write(&tmp, data)?;
    // `fs::rename` replaces an existing destination atomically on both Unix and
    // Windows (MoveFileEx with REPLACE_EXISTING); never delete the old config
    // first, or a crash between the two steps would lose all bookmarks.
    if let Err(e) = fs::rename(&tmp, &p) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}
impl Git {
    pub fn add_bookmark(
        &self,
        config: &mut AppConfig,
        path: &Path,
        group: Option<String>,
    ) -> GitResult<Bookmark> {
        let root = self.repo_root(path)?;
        let canon = canonical_path(&root);
        if !canon.exists() {
            return Err(GitError {
                message: format!("路径不存在: {}", canon.display()),
            });
        }
        if let Some(b) = config
            .bookmarks
            .iter()
            .find(|b| canonical_path(&b.path) == canon)
        {
            return Ok(b.clone());
        }
        let name = canon
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or("Repository")
            .to_string();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        canon.hash(&mut hasher);
        let id = format!("{}-{:016x}", name, hasher.finish());
        let b = Bookmark {
            id,
            name,
            path: canon,
            group,
        };
        config.bookmarks.push(b.clone());
        Ok(b)
    }
    pub fn remove_bookmark(&self, config: &mut AppConfig, path_or_id: &str) -> bool {
        let old = config.bookmarks.len();
        config
            .bookmarks
            .retain(|b| b.id != path_or_id && b.path.to_string_lossy() != path_or_id);
        old != config.bookmarks.len()
    }
    pub fn rename_bookmark(&self, config: &mut AppConfig, id: &str, name: &str) -> bool {
        if name.trim().is_empty() {
            return false;
        }
        if let Some(b) = config.bookmarks.iter_mut().find(|b| b.id == id) {
            b.name = name.trim().to_string();
            true
        } else {
            false
        }
    }
}
