//! 会话文件原语：遍历、按行打开、JSONL 校验、元数据指纹、默认家目录。
//!
//! 不负责内容指纹、指纹命中、截断保护、对账或两段提交。

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn default_home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn validate_jsonl(content: &str) -> Result<(), String> {
    for (index, line) in content.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // 只校验语法，不建 `Value` 树——正文随后由适配器逐行解析，这里没必要留下整份堆表示。
        serde_json::from_str::<serde::de::IgnoredAny>(line)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", index + 1))?;
    }
    Ok(())
}

/// `validate_jsonl` 的磁盘流式版本：按行读取校验，不把整份文件读进内存。
/// 供流式 jsonl 适配器使用；只读一遍磁盘（内容随后交给适配器再读一遍，
/// 这时文件通常已经在 OS page cache 里，重复读盘的代价远小于把整份文件留在内存里）。
pub fn validate_jsonl_file(path: &Path) -> Result<(), String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|error| format!("第 {} 行读取失败：{error}", index + 1))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        serde_json::from_str::<serde::de::IgnoredAny>(line)
            .map_err(|error| format!("第 {} 行 JSON 无效：{error}", index + 1))?;
    }
    Ok(())
}

/// 打开文件并按行流式产出内容；打开失败时返回空迭代器——调用方已经在
/// `validate_jsonl_file` 里对同一个 `path` 做过一次可读性检查，这里理论上不会失败。
pub fn open_jsonl_lines(path: &Path) -> Box<dyn Iterator<Item = String>> {
    match fs::File::open(path) {
        Ok(file) => Box::new(BufReader::new(file).lines().map_while(Result::ok)),
        Err(_) => Box::new(std::iter::empty()),
    }
}

pub fn metadata_fingerprint(path: &Path) -> String {
    let Ok(meta) = fs::metadata(path) else {
        return "missing".to_string();
    };
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!(
            "{}:{modified}:{}:{}:{}",
            meta.len(),
            meta.ino(),
            meta.ctime(),
            meta.ctime_nsec()
        )
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        format!(
            "{}:{modified}:{}:{}",
            meta.len(),
            meta.creation_time(),
            meta.file_attributes()
        )
    }
    #[cfg(not(any(unix, windows)))]
    format!("{}:{modified}", meta.len())
}

pub fn walk_files(root: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
    walk_matching(root, |path| {
        path.extension()
            .and_then(|value| value.to_str())
            .map(|value| value.eq_ignore_ascii_case(extension))
            .unwrap_or(false)
    })
}

pub fn walk_suffix(root: &Path, suffix: &str) -> Result<Vec<PathBuf>, String> {
    walk_matching(root, |path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.ends_with(suffix))
            .unwrap_or(false)
    })
}

fn walk_matching(root: &Path, matches: impl Fn(&Path) -> bool) -> Result<Vec<PathBuf>, String> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let entries =
        fs::read_dir(root).map_err(|error| format!("扫描目录 {} 失败：{error}", root.display()))?;
    let mut output = Vec::new();
    let mut stack = entries
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|error| format!("扫描目录 {} 失败：{error}", root.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    while let Some(path) = stack.pop() {
        let file_type = fs::symlink_metadata(&path)
            .map_err(|error| format!("扫描目录 {} 失败：{error}", path.display()))?
            .file_type();
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            let entries = fs::read_dir(&path)
                .map_err(|error| format!("扫描目录 {} 失败：{error}", path.display()))?;
            stack.extend(
                entries
                    .map(|entry| {
                        entry
                            .map(|entry| entry.path())
                            .map_err(|error| format!("扫描目录 {} 失败：{error}", path.display()))
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            );
        } else if file_type.is_file() && matches(&path) {
            output.push(path);
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(paths: &[PathBuf]) -> Vec<String> {
        let mut names = paths
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    #[test]
    fn walk_finds_nested_files_skips_missing_roots_and_names_scan_errors() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("absent");
        assert_eq!(
            walk_files(&missing, "jsonl").unwrap(),
            Vec::<PathBuf>::new()
        );
        assert_eq!(
            walk_suffix(&missing, ".jsonl.zst").unwrap(),
            Vec::<PathBuf>::new()
        );

        let nested = root.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        std::fs::write(nested.join("session.JSONL"), b"{}\n").unwrap();
        std::fs::write(root.path().join("notes.txt"), b"nope").unwrap();
        std::fs::write(root.path().join("plain.jsonl"), b"{}\n").unwrap();
        std::fs::write(root.path().join("rollout.jsonl.zst"), b"z").unwrap();
        std::fs::write(nested.join("other.jsonl.zst"), b"z").unwrap();
        std::fs::write(root.path().join("bare.zst"), b"z").unwrap();

        assert_eq!(
            names(&walk_files(root.path(), "jsonl").unwrap()),
            vec!["plain.jsonl".to_string(), "session.JSONL".to_string()]
        );
        assert_eq!(
            names(&walk_suffix(root.path(), ".jsonl.zst").unwrap()),
            vec![
                "other.jsonl.zst".to_string(),
                "rollout.jsonl.zst".to_string()
            ]
        );

        let file = root.path().join("plain.jsonl");
        let error = walk_files(&file, "jsonl").unwrap_err();
        assert!(error.contains("扫描目录"), "{error}");
        assert!(error.contains(&file.display().to_string()), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn walk_skips_symlink_files_and_does_not_descend_symlink_dirs() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("kept.jsonl"), b"{}\n").unwrap();
        let outside = tempfile::tempdir().unwrap();
        let hidden = outside.path().join("only-via-link.jsonl");
        std::fs::write(&hidden, b"{}\n").unwrap();
        std::os::unix::fs::symlink(&hidden, root.path().join("linked.jsonl")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("linked-dir")).unwrap();

        assert_eq!(
            names(&walk_files(root.path(), "jsonl").unwrap()),
            vec!["kept.jsonl".to_string()]
        );
    }

    #[test]
    fn open_jsonl_lines_returns_raw_lines_or_empty_when_missing() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        std::fs::write(&path, b" {\"ok\":1} \n\nsecond\n").unwrap();
        let lines: Vec<String> = open_jsonl_lines(&path).collect();
        assert_eq!(
            lines,
            vec![
                " {\"ok\":1} ".to_string(),
                String::new(),
                "second".to_string()
            ]
        );
        let missing: Vec<String> = open_jsonl_lines(&root.path().join("gone.jsonl")).collect();
        assert!(missing.is_empty());
    }

    #[test]
    fn validate_jsonl_skips_blank_lines_and_names_the_bad_line() {
        assert!(validate_jsonl("\n  \n").is_ok());
        assert!(validate_jsonl("{\"a\":1}\n").is_ok());
        let error = validate_jsonl("{\"a\":1}\nnot-json\n").unwrap_err();
        assert!(error.contains("第 2 行"), "{error}");
        assert!(error.contains("JSON 无效"), "{error}");

        let root = tempfile::tempdir().unwrap();
        let good = root.path().join("good.jsonl");
        std::fs::write(&good, b"\n{\"a\":1}\n").unwrap();
        assert!(validate_jsonl_file(&good).is_ok());
        let bad = root.path().join("bad.jsonl");
        std::fs::write(&bad, b"\n\n{\n").unwrap();
        let error = validate_jsonl_file(&bad).unwrap_err();
        assert!(error.contains("第 3 行"), "{error}");
        let missing = validate_jsonl_file(&root.path().join("gone.jsonl")).unwrap_err();
        assert!(!missing.contains("第 "), "{missing}");
    }

    #[test]
    fn metadata_fingerprint_reports_missing_or_byte_length() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("gone.jsonl");
        assert_eq!(metadata_fingerprint(&missing), "missing");

        let path = root.path().join("session.jsonl");
        std::fs::write(&path, b"abcd").unwrap();
        let fingerprint = metadata_fingerprint(&path);
        assert_eq!(fingerprint.split(':').next(), Some("4"));
        assert_eq!(metadata_fingerprint(&path), fingerprint);
        #[cfg(unix)]
        assert_eq!(fingerprint.split(':').count(), 5, "{fingerprint}");
        #[cfg(windows)]
        assert_eq!(fingerprint.split(':').count(), 4, "{fingerprint}");

        std::fs::write(&path, b"ab").unwrap();
        let shrunk = metadata_fingerprint(&path);
        assert_eq!(shrunk.split(':').next(), Some("2"));
        assert_ne!(shrunk, fingerprint);
    }
}
