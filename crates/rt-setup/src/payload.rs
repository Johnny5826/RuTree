//! Shared wire format for build.rs and the installer. All integers are little endian.
use std::{collections::HashSet, io};

const MAGIC: &[u8; 10] = b"RUTREEPAY1";
const MAX_FILES: usize = 100_000;
const MAX_FILE: u64 = 1024 * 1024 * 1024;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn valid_component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && name.encode_utf16().count() <= 255
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
        )
        && !["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        })
}

pub fn validate(name: &str) -> io::Result<()> {
    if name.len() > 32767
        || !name.split('/').all(valid_component)
        || matches!(
            name.split('/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "install.json" | "uninstall.exe"
        )
    {
        return Err(invalid(&format!("非法负载路径 {name:?}")));
    }
    Ok(())
}

fn register(names: &mut HashSet<String>, name: &str) -> io::Result<()> {
    validate(name)?;
    if !names.insert(name.to_lowercase()) {
        return Err(invalid("负载文件名重复"));
    }
    Ok(())
}

fn check_tree(names: &HashSet<String>) -> io::Result<()> {
    for path in names {
        if path
            .match_indices('/')
            .any(|(i, _)| names.contains(&path[..i]))
        {
            return Err(invalid("负载文件与目录重名"));
        }
    }
    Ok(())
}

#[cfg_attr(not(test), allow(dead_code))]
pub mod pack {
    use super::*;
    use flate2::{write::DeflateEncoder, Compression};
    use std::io::Write;

    pub fn encode(
        files: impl IntoIterator<Item = io::Result<(String, Vec<u8>)>>,
    ) -> io::Result<Vec<u8>> {
        let mut out = MAGIC.to_vec();
        out.extend(0_u32.to_le_bytes());
        let mut names = HashSet::new();
        for file in files {
            let (name, bytes) = file?;
            register(&mut names, &name)?;
            if names.len() > MAX_FILES || bytes.len() as u64 > MAX_FILE {
                return Err(invalid("负载超出大小或条目上限"));
            }
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
            encoder.write_all(&bytes)?;
            let compressed = encoder.finish()?;
            let use_deflate = compressed.len() < bytes.len();
            let stored = if use_deflate { &compressed } else { &bytes };
            out.extend((name.len() as u32).to_le_bytes());
            out.extend(name.as_bytes());
            out.extend((bytes.len() as u64).to_le_bytes());
            out.push(u8::from(use_deflate));
            out.extend((stored.len() as u64).to_le_bytes());
            out.extend(stored);
        }
        check_tree(&names)?;
        out[MAGIC.len()..][..4].copy_from_slice(&(names.len() as u32).to_le_bytes());
        Ok(out)
    }
}

pub mod unpack {
    use super::*;
    use flate2::read::DeflateDecoder;
    use std::io::{Read, Write};

    pub struct Entry<'a> {
        pub name: &'a str,
        pub size: u64,
        compressed: bool,
        data: &'a [u8],
    }

    impl Entry<'_> {
        pub fn extract(&self, mut out: impl Write) -> io::Result<()> {
            if self.compressed {
                let mut decoder = DeflateDecoder::new(self.data);
                let len = io::copy(&mut decoder.by_ref().take(self.size + 1), &mut out)?;
                if len != self.size || decoder.total_in() != self.data.len() as u64 {
                    return Err(invalid("负载解压长度不匹配"));
                }
                Ok(())
            } else {
                out.write_all(self.data)
            }
        }
    }

    fn take<'a>(src: &mut &'a [u8], count: u64) -> io::Result<&'a [u8]> {
        if count > src.len() as u64 {
            return Err(invalid("安装负载已截断"));
        }
        let (head, rest) = src.split_at(count as usize);
        *src = rest;
        Ok(head)
    }

    fn read<const N: usize>(src: &mut &[u8]) -> io::Result<[u8; N]> {
        let mut buf = [0; N];
        src.read_exact(&mut buf)?;
        Ok(buf)
    }

    pub fn parse(mut src: &[u8]) -> io::Result<Vec<Entry<'_>>> {
        if take(&mut src, MAGIC.len() as u64)? != MAGIC {
            return Err(invalid("安装负载标识错误"));
        }
        let count = u32::from_le_bytes(read(&mut src)?) as usize;
        if count > MAX_FILES {
            return Err(invalid("负载条目过多"));
        }
        let mut files = Vec::new();
        let mut names = HashSet::new();
        for _ in 0..count {
            let len = u32::from_le_bytes(read(&mut src)?);
            let name = std::str::from_utf8(take(&mut src, len.into())?)
                .map_err(|_| invalid("负载路径编码错误"))?;
            register(&mut names, name)?;
            let size = u64::from_le_bytes(read(&mut src)?);
            let [flag] = read(&mut src)?;
            let stored = u64::from_le_bytes(read(&mut src)?);
            if flag > 1 || size > MAX_FILE || stored > MAX_FILE || (flag == 0 && stored != size) {
                return Err(invalid("无效的压缩标志或文件长度"));
            }
            let data = take(&mut src, stored)?;
            files.push(Entry {
                name,
                size,
                compressed: flag == 1,
                data,
            });
        }
        check_tree(&names)?;
        if !src.is_empty() {
            return Err(invalid("负载存在额外数据"));
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_raw_and_deflate() {
        let src = pack::encode([
            Ok(("assets/图 片.png".into(), vec![5; 4096])),
            Ok(("RuTree.exe".into(), vec![1, 2])),
        ])
        .unwrap();
        let files = unpack::parse(&src).unwrap();
        assert_eq!(files[0].name, "assets/图 片.png");
        assert_eq!(files[0].size, 4096);
        assert!(src.len() < 4096);
        let mut out = Vec::new();
        for file in files {
            file.extract(&mut out).unwrap();
        }
        assert_eq!(out, [vec![5; 4096], vec![1, 2]].concat());
        assert!(unpack::parse(&pack::encode([]).unwrap())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn reject_ambiguous_or_unsafe_members() {
        for bad in [
            "",
            "../x",
            "/abs",
            "x/../../bad",
            "a//b",
            "x/.",
            "a\\b",
            "x\0",
            "C:/x",
            "c:x",
            "x:stream",
            "x/foo.",
            "file ",
            "aux.txt",
            "Com1.log",
            "LPT²",
            "x/CON .txt",
            "uninstall.EXE",
            "install.json/test",
            "a?b",
        ] {
            assert!(pack::encode([Ok((bad.into(), vec![]))]).is_err(), "{bad:?}");
        }
        for pair in [["foo", "FOO"], ["a/b", "A"]] {
            assert!(pack::encode(pair.map(|n| Ok((n.into(), vec![])))).is_err());
        }
    }

    #[test]
    fn validate_again_at_read_time() {
        let mut src = pack::encode([Ok(("aa/b".into(), vec![1]))]).unwrap();
        for n in 0..src.len() {
            assert!(unpack::parse(&src[..n]).is_err());
        }
        let flag = MAGIC.len() + 8 + 4 + 8;
        src[flag] = 2;
        assert!(unpack::parse(&src).is_err());
        src[flag] = 0;
        src[18..20].copy_from_slice(b"..");
        assert!(unpack::parse(&src).is_err());
    }
}
