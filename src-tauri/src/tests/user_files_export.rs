use std::fs;
use std::path::Path;

use crate::user_files::{write_export, write_export_png_directory};

#[test]
fn write_export_accepts_svg_atomically_and_rejects_overwrite_or_forbidden_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let svg_path = dir.path().join("wrapped-poster.svg");
    let svg_bytes = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\"></svg>";

    let written = write_export(&svg_path, svg_bytes, None).unwrap();
    assert_eq!(written.byte_size, svg_bytes.len() as u64);
    assert_eq!(fs::read(&svg_path).unwrap(), svg_bytes);

    // 禁止覆盖既有目标（no-clobber）
    let overwrite_err = write_export(&svg_path, b"<svg/>", None).unwrap_err();
    assert!(overwrite_err.contains("已存在"), "{overwrite_err}");
    assert_eq!(fs::read(&svg_path).unwrap(), svg_bytes);

    // 拒绝传入 expected_mtime 的覆盖尝试
    let mtime_err = write_export(&svg_path, b"<svg/>", Some("2026-01-01T00:00:00Z")).unwrap_err();
    assert!(mtime_err.contains("已存在"), "{mtime_err}");

    // 拒绝未授权后缀
    for forbidden in [
        "report.html",
        "run.sh",
        "payload.js",
        "binary.exe",
        "README",
    ] {
        let path = dir.path().join(forbidden);
        let err = write_export(&path, b"blocked", None).unwrap_err();
        assert!(err.contains("不在可写名单"), "{forbidden}: {err}");
        assert!(!path.exists(), "{forbidden} should not be created");
    }

    // 拒绝相对路径与含父目录穿越的路径
    assert!(write_export(Path::new("relative.svg"), svg_bytes, None).is_err());
    let traversing = dir.path().join("sub").join("..").join("escaped.svg");
    assert!(write_export(&traversing, svg_bytes, None).is_err());
}

#[test]
fn write_export_png_directory_creates_new_subdir_atomically_without_clobbering_siblings() {
    let parent = tempfile::tempdir().unwrap();
    let existing = parent
        .path()
        .join("mabiao-report-2026-08-10-20261215-120000");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("01-cover.png"), b"keep-me").unwrap();

    let files: Vec<(&str, &[u8])> = vec![
        ("01-cover.png", b"\x89PNG-cover"),
        ("02-overview.png", b"\x89PNG-overview"),
        ("03-persona.png", b"\x89PNG-persona"),
    ];

    let created = write_export_png_directory(
        parent.path(),
        "mabiao-report-2026-08-10-20261215-120000-",
        &files,
    )
    .unwrap();

    assert!(created.is_dir());
    assert_eq!(created.parent(), Some(parent.path()));
    assert_ne!(created, existing);
    let dir_name = created.file_name().unwrap().to_str().unwrap();
    assert!(
        dir_name.starts_with("mabiao-report-2026-08-10-20261215-120000-"),
        "unexpected dir name: {dir_name}"
    );

    assert_eq!(
        fs::read(created.join("01-cover.png")).unwrap(),
        b"\x89PNG-cover"
    );
    assert_eq!(
        fs::read(created.join("02-overview.png")).unwrap(),
        b"\x89PNG-overview"
    );
    assert_eq!(
        fs::read(created.join("03-persona.png")).unwrap(),
        b"\x89PNG-persona"
    );
    // 既有兄弟目录内容毫发无损
    assert_eq!(fs::read(existing.join("01-cover.png")).unwrap(), b"keep-me");
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 2);
}

#[test]
fn write_export_png_directory_rejects_invalid_parent_prefix_filenames_and_extensions() {
    let parent = tempfile::tempdir().unwrap();
    let valid: Vec<(&str, &[u8])> = vec![("01-cover.png", b"\x89PNG")];

    // 相对父目录与不存在的父目录
    assert!(
        write_export_png_directory(Path::new("relative-dir"), "mabiao-report-", &valid).is_err()
    );
    assert!(
        write_export_png_directory(&parent.path().join("missing"), "mabiao-report-", &valid)
            .is_err()
    );

    // 父路径指向普通文件
    let plain_file = parent.path().join("not-a-dir.txt");
    fs::write(&plain_file, b"hi").unwrap();
    assert!(write_export_png_directory(&plain_file, "mabiao-report-", &valid).is_err());

    // 非法子目录前缀
    for bad_prefix in ["", ".", "..", "a/b", "a\\b"] {
        assert!(
            write_export_png_directory(parent.path(), bad_prefix, &valid).is_err(),
            "prefix `{bad_prefix}` must be rejected"
        );
    }

    // 空批次
    assert!(write_export_png_directory(parent.path(), "mabiao-report-", &[]).is_err());

    // 含 ..、路径分隔符、隐藏文件、非 .png 后缀的文件名全部拒绝，且不在父目录留下空子目录
    let before_count = fs::read_dir(parent.path()).unwrap().count();
    for bad_name in [
        "",
        ".",
        "..",
        "../evil.png",
        "sub/01-cover.png",
        "sub\\01-cover.png",
        ".png",
        ".hidden.png",
        "01-cover.svg",
        "01-cover.html",
        "01-cover.sh",
        "01-cover.jpg",
        "01-cover.PNG",
        "01-cover",
    ] {
        let batch = vec![
            ("01-ok.png", b"\x89PNG".as_slice()),
            (bad_name, b"bad".as_slice()),
        ];
        assert!(
            write_export_png_directory(parent.path(), "mabiao-report-", &batch).is_err(),
            "filename `{bad_name}` must be rejected"
        );
    }

    // 重复文件名拒绝
    let dup = vec![
        ("01-cover.png", b"a".as_slice()),
        ("01-cover.png", b"b".as_slice()),
    ];
    assert!(write_export_png_directory(parent.path(), "mabiao-report-", &dup).is_err());

    // 所有非法批次均不应创建残留目录
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), before_count);
}
