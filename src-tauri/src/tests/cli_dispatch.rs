use crate::cli::{quota_compat, CompatExit, Outcome};

use super::cli_support::{self, code, run, scratch};

const COMPAT_HELP: &str = "\
用法: mabiao-quota [--refresh]
  不带参数  读本机缓存的官方额度，不联网
  --refresh 先取一次再输出（冷却中的账号会被跳过）
";

#[test]
fn no_args_launches_the_gui_and_unknown_commands_do_not() {
    let scratch = scratch();
    let mut io = crate::cli::Io::capture();
    let outcome = crate::cli::dispatch(Vec::new(), &mut io, &scratch.env);
    assert!(matches!(outcome, Outcome::LaunchGui));
    assert!(io.stdout_str().is_empty());

    let (outcome, _, stderr) = run(&["nope"], &scratch.env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知子命令：nope"), "{stderr}");

    let (outcome, _, stderr) = run(&["--nope"], &scratch.env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知参数：--nope"), "{stderr}");

    let (outcome, stdout, stderr) = run(&["--open", "today"], &scratch.env);
    assert!(matches!(outcome, Outcome::LaunchGui), "{stdout} {stderr}");
    let (outcome, _, stderr) = run(&["--open", "nope"], &scratch.env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知打开目标"), "{stderr}");
    let (outcome, _, _) = run(&["stats"], &scratch.env);
    assert!(
        matches!(outcome, Outcome::Exit(_)),
        "子命令不能被图形启动吞掉"
    );
}

#[test]
fn subcommand_help_and_unknown_flags_have_stable_exits() {
    let scratch = scratch();
    let env = &scratch.env;
    for command in [
        "statusline",
        "quota",
        "stats",
        "search",
        "export",
        "push",
        "mcp",
    ] {
        let (outcome, stdout, stderr) = run(&[command, "--help"], env);
        assert_eq!(code(outcome), 0, "{command} {stderr}");
        assert!(stdout.contains("用法"), "{command}: {stdout}");
        assert!(stderr.is_empty(), "{command}: {stderr}");
    }

    for command in ["statusline", "quota", "stats", "search", "mcp"] {
        let (outcome, _, stderr) = run(&[command, "--wat"], env);
        assert_eq!(code(outcome), 2, "{command}");
        assert!(stderr.contains("未知参数：--wat"), "{command}: {stderr}");
    }
    let (outcome, _, stderr) = run(&["export", "nope"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知导出对象"), "{stderr}");
    let (outcome, _, stderr) = run(&["export", "daily", "--wat"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知参数：--wat"), "{stderr}");
    let (outcome, _, stderr) = run(&["push", "nope"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知推送动作"), "{stderr}");
    let (outcome, _, stderr) = run(&["push", "preview", "--wat"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知参数：--wat"), "{stderr}");
    let (outcome, _, stderr) = run(&["stats", "--from", "--to"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("参数 --from 缺少取值"), "{stderr}");
    let (outcome, _, stderr) = run(&["quota", "--provider", "--compact"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("参数 --provider 缺少取值"), "{stderr}");
    let (outcome, stdout, stderr) = run(&["stats", "--from=--weird"], env);
    assert_eq!(code(outcome), 0, "{stderr}");
    assert!(stdout.contains("total_tokens"), "{stdout}");
    let (outcome, _, stderr) = run(&["quota", "extra"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("多余参数：extra"), "{stderr}");
    let (outcome, _, stderr) = run(&["stats", "--format", "yaml"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("未知格式"), "{stderr}");
    let (outcome, _, stderr) = run(&["search", "--limit", "0"], env);
    assert_eq!(code(outcome), 2);
    assert!(stderr.contains("--limit"), "{stderr}");
}

#[test]
fn quota_compat_keeps_the_original_help_and_empty_json() {
    let scratch = scratch();
    match quota_compat(&["--help".to_string()], &scratch.env) {
        CompatExit::Stdout(text) => assert_eq!(text, COMPAT_HELP),
        CompatExit::Stderr { code, text } => panic!("{code} {text}"),
    }
    match quota_compat(&["--nope".to_string()], &scratch.env) {
        CompatExit::Stderr { code, text } => {
            assert_eq!(code, 2);
            assert_eq!(text, "未知参数：--nope（可用：--refresh）");
        }
        CompatExit::Stdout(text) => panic!("{text}"),
    }
    let text = cli_support::stdout_of(quota_compat(&[], &scratch.env));
    let dto: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(dto["rows"], serde_json::json!([]));
    assert_eq!(dto["alerts_enabled"], false);
    assert_eq!(dto["stale_after_minutes"], 10);
    assert_eq!(dto["undetected"], serde_json::json!([]));
    assert_eq!(dto["hidden_providers"], serde_json::json!([]));
    assert!(text.ends_with('\n'));
    assert!(!scratch.env.db.exists());
}

#[test]
fn root_help_lists_the_subcommands() {
    let scratch = scratch();
    let (outcome, stdout, _) = run(&["--help"], &scratch.env);
    assert_eq!(code(outcome), 0);
    for name in [
        "statusline",
        "quota",
        "stats",
        "search",
        "export",
        "push",
        "mcp",
    ] {
        assert!(stdout.contains(name), "{stdout}");
    }
}
