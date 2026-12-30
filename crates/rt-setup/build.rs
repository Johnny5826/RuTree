use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

#[path = "src/payload.rs"]
#[allow(dead_code)] // The decoder is used by the binary, the encoder by this script.
mod payload;

#[cfg(windows)]
#[path = "../../scripts/windows_resource.rs"]
mod windows_resource;

fn collect(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for child in fs::read_dir(dir)? {
        let child = child?;
        let name = child
            .file_name()
            .into_string()
            .map_err(|_| io::Error::other("non-UTF-8 path"))?;
        let relative = format!("{prefix}{name}");
        payload::validate(&relative)?;
        let kind = child.file_type()?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if child.metadata()?.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("reparse point in setup payload"));
            }
        }
        if kind.is_dir() {
            collect(&child.path(), &format!("{relative}/"), files)?;
        } else if kind.is_file() {
            files.push((relative, child.path()));
        } else {
            return Err(io::Error::other("non-regular file in setup payload"));
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_resource::embed("RuTree 安装程序");
    }
    println!("cargo:rerun-if-env-changed=RT_SETUP_PAYLOAD_DIR");
    let root = env::var_os("RT_SETUP_PAYLOAD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../../dist/payload"));
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    if root.try_exists()? {
        collect(&root, "", &mut files)?;
        files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    }
    // Watch every payload file as well: replacing RuTree.exe in place changes
    // the file mtime without necessarily changing the directory mtime.
    for (_, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let bytes = payload::pack::encode(
        files
            .into_iter()
            .map(|(name, path)| fs::read(path).map(|data| (name, data))),
    )?;
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("payload.bin"), bytes)
}
