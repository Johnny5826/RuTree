use crate::{
    integration,
    options::{choose_install_dir, default_dir, normalize, within, Options, APP, PRODUCT, VERSION},
    payload::{self, unpack::Entry},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    env, fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const MANIFEST: &str = "install.json";
const UNINSTALL: &str = "uninstall.exe";

#[derive(Serialize, Deserialize)]
struct Manifest {
    product: String,
    version: String,
    installed_at: String,
    files: Vec<String>,
}

#[derive(Default)]
pub struct Report {
    pub links: Vec<String>,
    pub warnings: Vec<String>,
    pub deferred: bool,
}

pub fn directory(options: &Options) -> String {
    if let Some(dir) = &options.dir {
        return dir.clone();
    }
    if options.uninstall {
        if let Ok(exe) = env::current_exe() {
            if let Some(parent) = exe.parent() {
                if parent.join(APP).is_file() || parent.join(MANIFEST).is_file() {
                    return parent.to_string_lossy().into_owned();
                }
            }
        }
        if let Some(dir) = integration::location() {
            return dir;
        }
        return default_dir();
    }
    // A fresh install without --dir also becomes an in-place upgrade when a
    // previous RuTree installation is registered in HKCU.
    choose_install_dir(None, integration::detected_install().as_deref())
}

fn entries(bytes: &[u8]) -> io::Result<Vec<Entry<'_>>> {
    let files = payload::unpack::parse(bytes)?;
    if !files.iter().any(|f| f.name == APP && f.size > 0) {
        return Err(io::Error::other(format!(
            "安装负载缺少有效的 {APP}，请先运行 scripts/build_installer.ps1 重新生成安装器"
        )));
    }
    Ok(files)
}

// Reject junctions and symbolic links at every existing level, including the leaf.
// Otherwise even a well-formed "assets/..." entry could escape the install directory.
fn check_path(path: &Path) -> io::Result<()> {
    for part in path.ancestors() {
        match fs::symlink_metadata(part) {
            Ok(meta) if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 => {
                return Err(io::Error::other(format!(
                    "路径包含重解析点 {}",
                    part.display()
                )));
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn validate_root(dir: &Path) -> io::Result<()> {
    check_path(dir)?;
    // Protect an existing Java client and its subdirectories regardless of drive or brand.
    for part in dir.ancestors() {
        if let Some(name) = part.file_name() {
            let mut jar = name.to_owned();
            jar.push(".jar");
            if part.join(jar).is_file() {
                return Err(io::Error::other(
                    "不能选择已有 Java 客户端的安装目录或子目录",
                ));
            }
        }
    }
    for part in dir.ancestors() {
        if part.try_exists()? {
            if !part.is_dir() {
                return Err(io::Error::other("目标不是文件夹"));
            }
            let canonical = fs::canonicalize(part)?;
            let resolved = canonical.to_string_lossy();
            let actual = resolved.strip_prefix(r"\\?\").unwrap_or(&resolved);
            if actual.to_lowercase() != part.to_string_lossy().to_lowercase() {
                return Err(io::Error::other("请使用实际目录全名，不能使用路径别名"));
            }
            return Ok(());
        }
    }
    Err(io::Error::other("目标磁盘不存在"))
}

fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("无效文件路径"))?;
    check_path(path)?;
    fs::create_dir_all(parent)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    write(temp.as_file_mut())?;
    // Explorer and other Windows services can briefly hold newly installed
    // executables open. Keep the actual file intact until replacement succeeds.
    let mut temp = temp.into_temp_path();
    for attempt in 0..=12 {
        match temp.persist(path) {
            Ok(()) => return Ok(()),
            Err(err) if attempt < 12 && matches!(err.error.raw_os_error(), Some(5 | 32)) => {
                temp = err.path;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(err) => return Err(err.error),
        }
    }
    unreachable!()
}

fn install(
    options: &Options,
    dir: &Path,
    files: &[Entry<'_>],
    progress: &mut impl FnMut(f32, &str),
) -> io::Result<Report> {
    let exe = env::current_exe()?;
    let uninstaller = dir.join(UNINSTALL);
    let manifest = dir.join(MANIFEST);
    for name in files.iter().map(|f| f.name).chain([UNINSTALL, MANIFEST]) {
        let path = dir.join(name);
        check_path(&path)?;
        if path.is_dir()
            || path
                .to_string_lossy()
                .eq_ignore_ascii_case(&exe.to_string_lossy())
        {
            return Err(io::Error::other(format!("安装路径冲突 {}", path.display())));
        }
    }
    fs::create_dir_all(dir)?;
    drop(NamedTempFile::new_in(dir)?);
    let exe_size = exe.metadata()?.len();
    let total = exe_size + files.iter().map(|f| f.size).sum::<u64>();
    let mut done = 0;
    for file in files {
        progress(0.90 * done as f32 / total as f32, file.name);
        atomic_write(&dir.join(file.name), |out| file.extract(out)).map_err(|e| {
            io::Error::other(format!(
                "写入 {} 失败，请关闭正在运行的程序后重试。{e}",
                file.name
            ))
        })?;
        done += file.size;
    }
    progress(0.90 * done as f32 / total as f32, UNINSTALL);
    atomic_write(&uninstaller, |out| {
        io::copy(&mut fs::File::open(&exe)?, out)?;
        Ok(())
    })?;
    progress(0.91, MANIFEST);
    let (installed_at, date) = integration::dates();
    let record = Manifest {
        product: PRODUCT.into(),
        version: VERSION.into(),
        installed_at,
        files: files.iter().map(|f| f.name.to_string()).collect(),
    };
    atomic_write(&manifest, |out| {
        serde_json::to_writer_pretty(out, &record)?;
        Ok(())
    })?;
    progress(0.94, "注册 Windows 卸载入口");
    integration::register(
        &dir.to_string_lossy(),
        total + manifest.metadata()?.len(),
        &date,
    )?;
    progress(0.97, "正在设置快捷方式");
    let mut report = Report::default();
    report.links = integration::shortcuts(options, dir, &mut report.warnings);
    Ok(report)
}

fn verify_manifest(record: &Manifest, files: &[Entry<'_>]) -> io::Result<()> {
    // Never interpret paths supplied by install.json as deletion instructions.
    if record.product != PRODUCT
        || record.version != VERSION
        || !record
            .files
            .iter()
            .map(String::as_str)
            .eq(files.iter().map(|f| f.name))
    {
        return Err(io::Error::other(
            "安装清单与安装包不匹配，请使用安装目录内的卸载程序",
        ));
    }
    Ok(())
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn remove_empty(dir: &Path) -> io::Result<()> {
    match fs::remove_dir(dir) {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Ok(())
        }
        result => result,
    }
}

fn data_directory(install: &Path) -> io::Result<PathBuf> {
    let custom = env::var("RUTREE_DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let raw = match &custom {
        Some(path) => path.clone(),
        None => format!(r"{}\RuTree", env::var("APPDATA").map_err(io::Error::other)?),
    };
    let path = normalize(&raw).map_err(io::Error::other)?;
    let root = PathBuf::from(&path);
    validate_root(&root)?;
    if within(&install.to_string_lossy(), &path)
        || within(&path, &install.to_string_lossy())
        || within(&env::current_exe()?.to_string_lossy(), &path)
        || root.join(".git").exists()
        || root.join("Cargo.toml").exists()
    {
        return Err(io::Error::other(
            "用户数据目录与程序或项目目录冲突，已停止清理",
        ));
    }
    if custom.is_some()
        && root.exists()
        && fs::read_dir(&root)?.next().is_some()
        && !root.join("config.json").is_file()
    {
        return Err(io::Error::other(
            "无法确认 RUTREE_DATA_DIR 是客户端数据目录，已停止清理",
        ));
    }
    Ok(root)
}

fn uninstall(
    options: &Options,
    dir: &Path,
    files: &[Entry<'_>],
    progress: &mut impl FnMut(f32, &str),
) -> io::Result<Report> {
    let manifest = dir.join(MANIFEST);
    let uninstaller = dir.join(UNINSTALL);
    let current = env::current_exe()?;
    let running_here =
        current.to_string_lossy().to_lowercase() == uninstaller.to_string_lossy().to_lowercase();
    for name in files.iter().map(|f| f.name).chain([MANIFEST, UNINSTALL]) {
        check_path(&dir.join(name))?;
    }
    if manifest.try_exists()? {
        let record: Manifest = serde_json::from_reader(fs::File::open(&manifest)?)?;
        verify_manifest(&record, files)?;
    } else if !(dir.join(APP).is_file()
        && uninstaller.is_file()
        && integration::location()
            .is_some_and(|s| s.to_lowercase() == dir.to_string_lossy().to_lowercase()))
    {
        return Err(io::Error::other("未找到此目录的 RuTree 安装记录"));
    }
    let data = options
        .purge_data
        .then(|| data_directory(dir))
        .transpose()?;
    // Fail before removing support files if the client is still running.
    remove_file(&dir.join(APP)).map_err(|e| io::Error::other(format!("请先退出 RuTree。{e}")))?;
    let mut parents = BTreeSet::new();
    for (i, entry) in files.iter().enumerate() {
        progress(0.80 * i as f32 / files.len() as f32, entry.name);
        let path = dir.join(entry.name);
        if entry.name != APP {
            remove_file(&path)?;
        }
        for ancestor in path.ancestors().skip(1).take_while(|&p| p != dir) {
            parents.insert(ancestor.to_owned());
        }
    }
    for sub in parents.iter().rev() {
        remove_empty(sub)?;
    }
    if let Some(data) = data {
        progress(0.84, "正在删除用户数据");
        if data.try_exists()? {
            fs::remove_dir_all(data)?;
        }
    }
    progress(0.89, "正在移除快捷方式");
    let mut report = Report::default();
    report.links = integration::shortcuts(options, dir, &mut report.warnings);
    progress(0.97, "正在移除卸载入口");
    integration::unregister(&dir.to_string_lossy())?;
    if running_here {
        integration::schedule_cleanup(dir)?;
        report.deferred = true;
    } else {
        remove_file(&uninstaller)?;
    }
    remove_file(&manifest)?;
    if !running_here {
        remove_empty(dir)?;
    }
    Ok(report)
}

pub fn execute(
    options: &Options,
    directory: &str,
    mut progress: impl FnMut(f32, &str),
) -> Result<Report, String> {
    let dir = PathBuf::from(normalize(directory)?);
    progress(0.0, "检查安装目录与文件清单");
    let files = entries(PAYLOAD).map_err(|e| e.to_string())?;
    validate_root(&dir).map_err(|e| e.to_string())?;
    let result = if options.uninstall {
        uninstall(options, &dir, &files, &mut progress)
    } else {
        install(options, &dir, &files, &mut progress)
    };
    progress(1.0, "完成");
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_java_client_is_protected_without_reserving_a_drive_path() {
        let temp = tempfile::tempdir().unwrap();
        let client = temp.path().join("Client");
        fs::create_dir(&client).unwrap();
        fs::write(client.join("Client.jar"), b"jar").unwrap();
        assert!(validate_root(&client).is_err());
        assert!(validate_root(&client.join("subdir")).is_err());
        assert!(validate_root(&temp.path().join("RuTree")).is_ok());
    }

    #[test]
    fn payload_requires_the_rutree_client() {
        for files in [
            vec![],
            vec![Ok(("Other.exe".into(), vec![1]))],
            vec![Ok(("RuTree.exe".into(), vec![]))],
        ] {
            let bytes = payload::pack::encode(files).unwrap();
            let message = entries(&bytes).err().unwrap().to_string();
            assert!(message.contains("RuTree.exe"));
            assert!(message.contains("scripts/build_installer.ps1"));
        }
    }

    #[test]
    fn manifest_cannot_add_or_substitute_paths() {
        let bytes = payload::pack::encode([Ok((APP.into(), vec![1]))]).unwrap();
        let files = entries(&bytes).unwrap();
        let mut m = Manifest {
            product: PRODUCT.into(),
            version: VERSION.into(),
            installed_at: String::new(),
            files: vec![APP.to_string()],
        };
        assert!(verify_manifest(&m, &files).is_ok());
        m.product = "Other Client".into();
        assert!(verify_manifest(&m, &files).is_err());
        m.product = PRODUCT.into();
        for name in ["../outside", "notes.txt", "D:/Windows/system32/x"] {
            m.files = vec![name.to_owned()];
            assert!(verify_manifest(&m, &files).is_err());
        }
    }
}
