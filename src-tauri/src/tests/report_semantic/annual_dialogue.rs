use super::*;
use crate::domain::ReportNarrativeParams;
use crate::report::narrative;

#[test]
fn annual_dialogue_uses_recurring_user_patterns_and_scopes_prompt_evidence() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();
    let now = local_time(2027, 1, 10, 12, 0);
    let project = "/Users/alice/SecretAtlas";
    let ts = "2026-09-08T04:00:00Z";
    let prices = PriceTable::default();
    let period = ReportPeriod {
        kind: ReportPeriodKind::Year,
        offset: 0,
        include_current: false,
        from: None,
        to: None,
    };
    let scan = |period| {
        analyze(
            &conn,
            home.path(),
            &prices,
            period,
            now,
            &AtomicBool::new(false),
        )
        .unwrap()
    };
    store::insert_records(&conn, &[usage_rec(ts, Source::Claude, project, "a", 1000)]).unwrap();
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "a",
        project,
        ts,
        ts,
        &[
            "先别改，先给方案，帮我看看 Rust SQLite 缓存超时的问题",
            "帮我看看 Rust SQLite 的缓存为什么超时？",
            "帮我看看 SQLite 连接池的配置",
            "继续",
            "/commit",
        ],
    );
    assert!(scan(period.clone())
        .distilled_pack
        .annual_dialogue
        .is_none());
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "b",
        project,
        ts,
        ts,
        &[
            "先出方案，在年报增加用户破防瞬间和用户口头禅",
            "这个缓存越改越慢，我真的快破防了！",
        ],
    );
    let result = scan(period.clone());
    let profile = result.distilled_pack.annual_dialogue.as_ref().unwrap();
    assert_eq!(profile.sessions, 2);
    assert_eq!(profile.user_turns, 5);
    assert_eq!(profile.longest_session_turns, 3);
    assert_eq!(profile.top_intents.len(), 1);
    assert_eq!(
        profile.top_intents[0].intent,
        crate::domain::ReportUserIntent::PlanFirst
    );
    assert_eq!(profile.top_intents[0].sessions, 2);
    let phrase = profile.recurring_phrase.as_ref().unwrap();
    assert_eq!(phrase.label, "先给方案");
    assert_eq!((phrase.sessions, phrase.turns), (2, 2));
    let moments = result.human_moments.unwrap();
    assert_eq!(moments.meltdown_count, 1);
    assert!(moments.meltdown_moments[0]
        .quote
        .baseline
        .contains("快破防了"));

    for language in ["zh-CN", "en"] {
        let params = ReportNarrativeParams {
            period: period.clone(),
            engine_id: "codex".into(),
            model: String::new(),
            language: language.into(),
            force: false,
        };
        let preview = narrative::preview(&conn, &prices, &params, now).unwrap();
        let calls = preview.dry_run_calls;
        assert_eq!(calls.len(), 3);
        assert!(!calls[0].prompt.contains("recurring_phrase"));
        assert!(calls[1].prompt.contains("快破防了"));
        assert!(calls[2].prompt.contains("\"label\": \"先给方案\""));
        assert!(calls[2].prompt.contains("\"user_turns\": 5"));
        assert!(calls[2].prompt.contains("\"intent\": \"plan_first\""));
        assert!(calls[2].prompt.contains("language_habits"));
        assert!(!calls[2].prompt.contains("快破防了"));
        assert!(!calls[2].prompt.contains("SecretAtlas"));
    }
    let custom = scan(ReportPeriod {
        kind: ReportPeriodKind::Custom,
        from: Some("2026-01-01".into()),
        to: Some("2026-12-31".into()),
        ..period
    });
    assert!(custom.distilled_pack.annual_dialogue.is_none());
}
