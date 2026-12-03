use std::path::Path;

use crate::domain::{InstructionEvidence, InstructionLoadStatus};

fn scan(home: &Path) -> crate::domain::GlobalInstructionDto {
    crate::instructions::scan(
        home,
        None,
        &crate::domain::InstructionUsageSummary::default(),
    )
}

fn source<'a>(
    dto: &'a crate::domain::GlobalInstructionDto,
    name: &str,
) -> &'a crate::domain::GlobalInstructionSourceRow {
    dto.sources
        .iter()
        .find(|row| row.source == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn file_named<'a>(
    row: &'a crate::domain::GlobalInstructionSourceRow,
    display: &str,
) -> &'a crate::domain::GlobalInstructionFile {
    row.files
        .iter()
        .find(|file| file.display_path == display)
        .unwrap_or_else(|| panic!("missing {display} in {}", row.source))
}

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

fn mtime(path: &Path) -> String {
    chrono::DateTime::<chrono::Utc>::from(std::fs::metadata(path).unwrap().modified().unwrap())
        .to_rfc3339()
}

#[test]
fn new_sources_follow_their_real_markdown_mechanisms() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    write(&root.join(".cline/rules/style.md"), "cline-rule\n");
    write(&root.join("Documents/Cline/Rules/extra.md"), "cline-docs\n");
    write(&root.join(".roo/rules/general.md"), "roo-general\n");
    write(&root.join(".roo/rules-code/code.md"), "roo-code\n");
    write(&root.join(".kilocode/rules/kilo.md"), "kilo-rule\n");
    write(&root.join(".config/zed/AGENTS.md"), "zed-agents\n");
    write(
        &root.join(".codeium/windsurf/memories/global_rules.md"),
        "windsurf-rules\n",
    );
    write(&root.join(".omp/agent/AGENTS.md"), "omp-agents\n");
    write(&root.join(".config/goose/.goosehints"), "goose-hints\n");
    write(&root.join(".trae/user_rules/zh.md"), "trae-rule\n");
    write(&root.join(".pi/agent/AGENTS.md"), "pi-agents\n");
    write(
        &root.join(".copilot/instructions/git.instructions.md"),
        "copilot-mod\n",
    );

    let dto = scan(root);
    assert_eq!(
        file_named(source(&dto, "cline"), "~/.cline/rules/style.md").content,
        "cline-rule\n"
    );
    assert!(file_named(source(&dto, "cline"), "~/Documents/Cline/Rules/extra.md").editable);
    let roo_mode = file_named(source(&dto, "roo"), "~/.roo/rules-code/code.md");
    assert_eq!(roo_mode.load_status, InstructionLoadStatus::Loaded);
    assert!(roo_mode
        .note
        .as_deref()
        .is_some_and(|note| note.contains("模式")));
    assert!(roo_mode.editable);
    assert!(file_named(source(&dto, "kilo"), "~/.kilocode/rules/kilo.md").editable);
    assert!(file_named(source(&dto, "zed"), "~/.config/zed/AGENTS.md").editable);
    assert!(
        file_named(
            source(&dto, "windsurf"),
            "~/.codeium/windsurf/memories/global_rules.md"
        )
        .editable
    );
    assert!(file_named(source(&dto, "omp"), "~/.omp/agent/AGENTS.md").editable);
    assert!(file_named(source(&dto, "goose"), "~/.config/goose/.goosehints").editable);
    assert!(file_named(source(&dto, "trae"), "~/.trae/user_rules/zh.md").editable);
    assert!(file_named(source(&dto, "pi"), "~/.pi/agent/AGENTS.md").editable);
    assert!(
        file_named(
            source(&dto, "copilot"),
            "~/.copilot/instructions/git.instructions.md"
        )
        .editable
    );

    let aider = &source(&dto, "aider").files[0];
    assert_eq!(aider.evidence, InstructionEvidence::NoMechanism);
    assert!(aider.abs_path.is_empty());
    assert!(!aider.editable);
}

#[test]
fn absent_markdown_sources_stay_not_created_and_aider_has_no_mechanism() {
    let home = tempfile::tempdir().unwrap();
    let dto = scan(home.path());
    for (name, display) in [
        ("cline", "~/.cline/rules/"),
        ("roo", "~/.roo/rules/"),
        ("kilo", "~/.kilocode/rules/"),
        ("zed", "~/.config/zed/AGENTS.md"),
        ("windsurf", "~/.codeium/windsurf/memories/global_rules.md"),
        ("omp", "~/.omp/agent/AGENTS.md"),
        ("goose", "~/.config/goose/.goosehints"),
        ("trae", "~/.trae/user_rules/"),
    ] {
        let file = file_named(source(&dto, name), display);
        assert_eq!(
            file.load_status,
            InstructionLoadStatus::NotCreated,
            "{name}"
        );
        assert_eq!(file.evidence, InstructionEvidence::Verified, "{name}");
    }
    assert_eq!(
        source(&dto, "aider").files[0].evidence,
        InstructionEvidence::NoMechanism
    );
}

#[test]
fn scan_never_reads_secret_configs_or_editor_databases() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let secret = "SECRET-MARKER-do-not-load";
    for rel in [
        ".aider.conf.yml",
        ".aider/CONVENTIONS.md",
        ".cline/data/settings/providers.json",
        ".config/zed/settings.json",
        ".config/goose/config.yaml",
        ".config/kilo/kilo.jsonc",
        ".kilocode/kilo.jsonc",
        ".codeium/windsurf/mcp_config.json",
        ".codeium/windsurf/memories/auto.pb",
        ".omp/agent/config.yml",
        ".omp/agent/.env",
        "Library/Application Support/Cursor/User/globalStorage/state.vscdb",
        "Library/Application Support/Zed/threads.db",
    ] {
        write(&root.join(rel), secret);
    }
    write(&root.join(".cline/rules/ok.md"), "visible-rule\n");

    let dto = scan(root);
    let blob = format!("{dto:?}");
    assert!(!blob.contains(secret), "扫描结果混入了不该读取的文件");
    assert!(blob.contains("visible-rule"));
    for rel in [
        ".aider.conf.yml",
        ".cline/data/settings/providers.json",
        ".config/zed/settings.json",
        ".config/goose/config.yaml",
        "Library/Application Support/Cursor/User/globalStorage/state.vscdb",
    ] {
        let path = root.join(rel);
        assert!(
            !crate::user_files::is_allowed(root, &path),
            "{rel} 不该可写"
        );
        assert!(
            !crate::instructions::is_allowed_to_open(root, &path),
            "{rel} 不该可打开"
        );
        let error = crate::user_files::write(root, root, &path, "nope", None).unwrap_err();
        assert!(error.contains("可写名单"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), secret);
    }
}

#[test]
fn codex_rules_stay_read_only() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".codex/rules/default.rules");
    write(&path, "third-party\n");
    let dto = scan(home.path());
    let rule = source(&dto, "codex")
        .files
        .iter()
        .find(|file| file.display_path.contains("rules/"))
        .expect("codex rules");
    assert!(!rule.editable);
    assert!(!crate::user_files::is_allowed(home.path(), &path));
}

#[test]
fn chinese_stopwords_do_not_flood_project_overlap() {
    let home = tempfile::tempdir().unwrap();
    write(
        &home.path().join(".claude/CLAUDE.md"),
        "的时候 可以 单元测试\n",
    );
    let project = tempfile::tempdir().unwrap();
    write(&project.path().join("AGENTS.md"), "的时候 可以 英文注释\n");

    let dto = crate::instructions::scan(
        home.path(),
        Some(project.path()),
        &crate::domain::InstructionUsageSummary::default(),
    );
    assert!(dto.hints.iter().all(|hint| hint.keyword != "的时候"));
    assert!(dto.hints.iter().all(|hint| hint.keyword != "可以"));
    assert!(
        dto.hints.is_empty(),
        "两侧没有共同的实词，不该因虚词共现 {:?}",
        dto.hints
    );
}

#[test]
fn chinese_content_words_still_overlap() {
    let home = tempfile::tempdir().unwrap();
    write(
        &home.path().join(".claude/CLAUDE.md"),
        "的时候，必须保留，单元测试。\n",
    );
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("AGENTS.md"),
        "铁律：单元测试。不能删。\n",
    );

    let dto = crate::instructions::scan(
        home.path(),
        Some(project.path()),
        &crate::domain::InstructionUsageSummary::default(),
    );
    assert!(dto.hints.iter().any(|hint| hint.keyword == "单元测试"));
    assert!(dto.hints.iter().all(|hint| hint.keyword != "的时候"));
}

#[test]
fn cross_tool_diff_shows_themes_missing_from_loaded_instructions() {
    let home = tempfile::tempdir().unwrap();
    write(
        &home.path().join(".claude/CLAUDE.md"),
        "回答使用中文。提交前跑单元测试。\n",
    );
    write(
        &home.path().join(".codex/AGENTS.md"),
        "提交前跑单元测试。偏好英文注释。\n",
    );

    let dto = scan(home.path());
    let themes: Vec<_> = dto
        .cross_tool
        .iter()
        .map(|item| item.theme.as_str())
        .collect();
    assert!(themes.contains(&"回答使用中文"), "{themes:?}");
    assert!(themes.contains(&"偏好英文注释"), "{themes:?}");
    assert!(!themes.contains(&"提交前跑单元测试"), "{themes:?}");
    let chinese = dto
        .cross_tool
        .iter()
        .find(|item| item.theme == "回答使用中文")
        .unwrap();
    assert_eq!(chinese.present_in, vec!["Claude".to_string()]);
    assert!(chinese.absent_in.iter().any(|name| name == "Codex"));
}

#[test]
fn claude_instruction_near_and_over_two_hundred_lines() {
    let home = tempfile::tempdir().unwrap();
    write(
        &home.path().join(".claude/CLAUDE.md"),
        &"rule\n".repeat(201),
    );
    let dto = scan(home.path());
    let finding = dto
        .findings
        .iter()
        .find(|item| item.display_path == "~/.claude/CLAUDE.md")
        .expect("line finding");
    assert_eq!(
        finding.kind,
        crate::domain::InstructionCheckupKind::OverLimit
    );
    assert!(finding.problem.contains("201"));
    assert!(finding.problem.contains("200"));

    write(
        &home.path().join(".claude/CLAUDE.md"),
        &"rule\n".repeat(160),
    );
    let dto = scan(home.path());
    let finding = dto
        .findings
        .iter()
        .find(|item| item.display_path == "~/.claude/CLAUDE.md")
        .expect("near finding");
    assert_eq!(
        finding.kind,
        crate::domain::InstructionCheckupKind::NearLimit
    );

    write(
        &home.path().join(".claude/CLAUDE.md"),
        &"rule\n".repeat(159),
    );
    let dto = scan(home.path());
    assert!(dto
        .findings
        .iter()
        .all(|item| item.display_path != "~/.claude/CLAUDE.md"));
}

#[test]
fn claude_memory_index_truncation_ignores_topic_files() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/projects/-Users-demo-app/memory");
    write(&dir.join("MEMORY.md"), &"item\n".repeat(201));
    write(&dir.join("note.md"), &"detail\n".repeat(201));

    let dto = scan(home.path());
    let memory: Vec<_> = dto
        .findings
        .iter()
        .filter(|item| item.display_path.contains("MEMORY.md") && item.problem.contains("200"))
        .collect();
    assert_eq!(memory.len(), 1);
    assert!(memory[0].problem.contains("25KB"));
    assert!(memory[0].consequence.contains("不会"));
    assert!(dto
        .findings
        .iter()
        .all(|item| !item.display_path.ends_with("note.md")));

    write(&dir.join("MEMORY.md"), &"x".repeat(25 * 1024 + 8));
    let dto = scan(home.path());
    assert!(dto.findings.iter().any(|item| {
        item.display_path.ends_with("MEMORY.md")
            && item.kind == crate::domain::InstructionCheckupKind::OverLimit
            && item.problem.contains("25KB")
    }));
}

#[test]
fn instruction_rollback_checks_mtime_and_writes_a_new_backup() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let path = home.path().join(".claude/CLAUDE.md");
    write(&path, "original\n");
    let first = mtime(&path);
    crate::user_files::write(home.path(), data.path(), &path, "edited\n", Some(&first)).unwrap();
    let backups =
        crate::user_files::list_instruction_backups(home.path(), data.path(), &path).unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        crate::user_files::read_instruction_backup(home.path(), data.path(), &path, &backups[0].id)
            .unwrap(),
        "original\n"
    );

    let stale = crate::user_files::rollback_instruction(
        home.path(),
        data.path(),
        &path,
        &backups[0].id,
        Some("2000-01-01T00:00:00+00:00"),
    )
    .unwrap_err();
    assert!(stale.contains("外部被修改"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited\n");

    let current = mtime(&path);
    crate::user_files::rollback_instruction(
        home.path(),
        data.path(),
        &path,
        &backups[0].id,
        Some(&current),
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "original\n");
    let after =
        crate::user_files::list_instruction_backups(home.path(), data.path(), &path).unwrap();
    assert!(after.len() >= 2);
    assert!(after.iter().any(|item| {
        crate::user_files::read_instruction_backup(home.path(), data.path(), &path, &item.id)
            .unwrap()
            == "edited\n"
    }));
}

#[test]
fn instruction_backup_rejects_foreign_paths_and_ids() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let secret = home.path().join(".aider.conf.yml");
    write(&secret, "api_key: SECRET\n");
    let error =
        crate::user_files::list_instruction_backups(home.path(), data.path(), &secret).unwrap_err();
    assert!(error.contains("可写名单"));
    assert_eq!(
        std::fs::read_to_string(&secret).unwrap(),
        "api_key: SECRET\n"
    );

    let path = home.path().join(".claude/CLAUDE.md");
    write(&path, "body\n");
    let bad = crate::user_files::read_instruction_backup(
        home.path(),
        data.path(),
        &path,
        "../.aider.conf.yml",
    )
    .unwrap_err();
    assert!(bad.contains("备份不存在"));
}
