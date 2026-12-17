use crate::test_support::*;

#[test]
fn local_day_filter_uses_local_midnight_and_end_as_utc_z() {
    let now = Local
        .with_ymd_and_hms(2026, 8, 17, 19, 22, 30)
        .single()
        .expect("fixed local time");
    let filter = crate::tray::local_day_filter(now);
    let from = filter.from.expect("from");
    let to = filter.to.expect("to");
    assert!(from.ends_with('Z'), "{from}");
    assert!(to.ends_with('Z'), "{to}");

    let from_local = chrono::DateTime::parse_from_rfc3339(&from)
        .unwrap()
        .with_timezone(&Local);
    let to_local = chrono::DateTime::parse_from_rfc3339(&to)
        .unwrap()
        .with_timezone(&Local);
    assert_eq!(from_local.date_naive(), now.date_naive());
    assert_eq!(
        from_local.time(),
        NaiveTime::from_hms_milli_opt(0, 0, 0, 0).unwrap()
    );
    assert_eq!(to_local.date_naive(), now.date_naive());
    assert_eq!(
        to_local.time(),
        NaiveTime::from_hms_milli_opt(23, 59, 59, 999).unwrap()
    );
}

#[test]
fn menu_bar_title_is_off_by_default_on_all_platforms() {
    assert!(!crate::tray::menu_bar_title_default("macos"));
    assert!(!crate::tray::menu_bar_title_default("linux"));
    assert!(!crate::tray::menu_bar_title_default("windows"));
    assert!(!crate::tray::menu_bar_text_enabled(None, "macos"));
    assert!(!crate::tray::menu_bar_text_enabled(None, "linux"));
    assert!(!crate::tray::menu_bar_text_enabled(None, "windows"));
    assert!(crate::tray::menu_bar_text_enabled(Some(true), "macos"));
    assert!(!crate::tray::menu_bar_text_enabled(Some(false), "macos"));
    assert!(crate::tray::menu_bar_text_enabled(Some(true), "linux"));
}

#[test]
fn label_prefs_view_defaults_to_icon_only_and_persists_explicit_toggle() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(crate::tray::LABEL_PREFS_NAME);

    let initial = crate::tray::label_prefs_view(&path, "macos");
    assert_eq!(initial.menu_bar_text, None);
    assert!(!initial.effective);

    crate::tray::save_label_prefs(
        &path,
        &crate::tray::TrayLabelPrefs {
            menu_bar_text: Some(true),
        },
    )
    .unwrap();
    let enabled = crate::tray::label_prefs_view(&path, "macos");
    assert_eq!(enabled.menu_bar_text, Some(true));
    assert!(enabled.effective);

    crate::tray::save_label_prefs(
        &path,
        &crate::tray::TrayLabelPrefs {
            menu_bar_text: Some(false),
        },
    )
    .unwrap();
    let disabled = crate::tray::label_prefs_view(&path, "macos");
    assert_eq!(disabled.menu_bar_text, Some(false));
    assert!(!disabled.effective);
}

#[test]
fn menu_bar_title_text_uses_today_spend_and_skips_when_disabled() {
    let quota = crate::official_quota::TightestQuota {
        provider: "Claude".into(),
        label: "5 小时".into(),
        used_percent: 80.0,
        stale: false,
    };
    assert_eq!(
        crate::tray::menu_bar_title_text(true, Some(1.5), false, Some(&quota)).as_deref(),
        Some("$1.50 · Claude 5 小时 80%")
    );
    assert_eq!(
        crate::tray::menu_bar_title_text(false, Some(1.5), false, Some(&quota)),
        None
    );
    assert_eq!(
        crate::tray::menu_bar_title_text(true, None, false, None).as_deref(),
        Some("$0.00")
    );
}

#[test]
fn tray_format_title_marks_unpriced() {
    assert_eq!(crate::tray::format_title(Some(1.23), false), "$1.23");
    assert_eq!(crate::tray::format_title(Some(1.23), true), "$1.23*");
    assert_eq!(crate::tray::format_title(None, false), "$0.00");
    assert_eq!(crate::tray::format_title(None, true), "—");
}

#[test]
fn today_filter_overview_matches_in_memory_and_excludes_other_days() {
    let now = Local::now();
    let filter = crate::tray::local_day_filter(now);
    let mut today = rec(
        &local_noon_iso(now.date_naive()),
        Source::Claude,
        "claude",
        "anthropic",
        "/p",
        "s-today",
        100,
    );
    today.native_cost = Some(1.5);
    let mut yesterday = rec(
        &local_noon_iso(now.date_naive() - chrono::Days::new(1)),
        Source::Codex,
        "gpt",
        "official",
        "/p",
        "s-yday",
        200,
    );
    yesterday.native_cost = Some(9.0);

    let records = vec![today, yesterday];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();

    let sql = query::overview(&conn, &filter, &prices).unwrap();
    let mem = aggregate::overview(&records, &filter, &prices);
    assert_eq!(sql.total_tokens, 100);
    assert_eq!(mem.total_tokens, 100);
    assert_eq!(sql.cost, Some(1.5));
    assert_eq!(mem.cost, Some(1.5));
    assert!(!sql.unpriced);
    assert!(!mem.unpriced);
}

#[test]
fn pending_tray_navigation_is_read_once_and_overwrites_unconsumed_target() {
    let slot = crate::tray::PendingTrayNavigation::default();
    assert_eq!(slot.take(), None);

    let worktime = crate::domain::TrayNavigationTarget::WorkTimeline {
        day: "2026-08-17".to_string(),
    };
    slot.set(worktime.clone());
    assert_eq!(slot.take(), Some(worktime));
    assert_eq!(slot.take(), None);

    slot.set(crate::domain::TrayNavigationTarget::ConversationCatalog);
    let latest = crate::domain::TrayNavigationTarget::ConversationDetail {
        source: "claude".to_string(),
        session_id: "sess-latest".to_string(),
    };
    slot.set(latest.clone());
    assert_eq!(slot.take(), Some(latest));
    assert_eq!(slot.take(), None);

    // Out-of-order async lookup cannot overwrite a newer click
    let stale_ticket = slot.begin_request();
    let newer = crate::domain::TrayNavigationTarget::WorkTimeline {
        day: "2026-08-18".to_string(),
    };
    slot.set(newer.clone());
    assert!(!slot.set_if_latest(
        stale_ticket,
        crate::domain::TrayNavigationTarget::ConversationCatalog
    ));
    assert_eq!(slot.take(), Some(newer));
}

#[test]
fn pending_tray_navigation_begin_request_clears_unconsumed_target_and_supersedes_prior_ticket() {
    let slot = crate::tray::PendingTrayNavigation::default();

    // Unconsumed target from TodayWorkTimeline must be cleared when ShowMain / newer request begins
    slot.set(crate::domain::TrayNavigationTarget::WorkTimeline {
        day: "2026-08-19".to_string(),
    });
    let ticket_a = slot.begin_request();
    assert_eq!(slot.take(), None);

    // A second begin_request (e.g. ShowMain while RecentConversation lookup is in flight)
    // invalidates ticket_a so late async completion cannot repopulate the slot
    let _ticket_b = slot.begin_request();
    assert!(!slot.set_if_latest(
        ticket_a,
        crate::domain::TrayNavigationTarget::ConversationCatalog
    ));
    assert_eq!(slot.take(), None);
}

#[test]
fn today_work_timeline_target_uses_local_calendar_date_and_snake_case_dto() {
    let now = Local
        .with_ymd_and_hms(2026, 8, 17, 23, 55, 0)
        .single()
        .expect("fixed local time");
    let target = crate::tray::today_work_timeline_target(now);
    assert_eq!(
        target,
        crate::domain::TrayNavigationTarget::WorkTimeline {
            day: "2026-08-17".to_string(),
        }
    );

    let json = serde_json::to_value(&target).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "kind": "work_timeline",
            "day": "2026-08-17",
        })
    );
    let catalog_json =
        serde_json::to_value(crate::domain::TrayNavigationTarget::ConversationCatalog).unwrap();
    assert_eq!(
        catalog_json,
        serde_json::json!({ "kind": "conversation_catalog" })
    );
    let action: crate::domain::TrayQuickAction =
        serde_json::from_value(serde_json::json!("today_work_timeline")).unwrap();
    assert_eq!(action, crate::domain::TrayQuickAction::TodayWorkTimeline);
}

#[allow(clippy::too_many_arguments)]
fn insert_session(
    conn: &rusqlite::Connection,
    source: &str,
    session_id: &str,
    project: &str,
    started_at: &str,
    ended_at: &str,
    file_available: bool,
    is_top_level: bool,
) {
    conn.execute(
        r#"
        INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at,
            source_file, file_available, is_top_level
        ) VALUES(?1, ?2, ?3, ?4, 'model-x', ?5, ?6, '/tmp/session.jsonl', ?7, ?8)
        "#,
        rusqlite::params![
            source,
            session_id,
            format!("title-{session_id}"),
            project,
            started_at,
            ended_at,
            file_available,
            is_top_level,
        ],
    )
    .unwrap();
}

#[test]
fn resolve_recent_conversation_target_falls_back_to_catalog_when_empty_or_ineligible() {
    let conn = store::open_memory().unwrap();
    assert_eq!(
        crate::conversation::latest_openable_session(&conn).unwrap(),
        None
    );
    assert_eq!(
        crate::tray::resolve_recent_conversation_target(&conn).unwrap(),
        crate::domain::TrayNavigationTarget::ConversationCatalog
    );

    // Bodyless sources (derived from CONVERSATION_ADAPTERS::has_conversation_body == false)
    insert_session(
        &conn,
        "warp",
        "s-warp",
        "/p",
        "2026-08-17T10:00:00Z",
        "2026-08-17T15:00:00Z",
        true,
        true,
    );
    insert_session(
        &conn,
        "aider",
        "s-aider",
        "/p",
        "2026-08-17T10:00:00Z",
        "2026-08-17T14:50:00Z",
        true,
        true,
    );
    insert_session(
        &conn,
        "windsurf",
        "s-windsurf",
        "/p",
        "2026-08-17T10:00:00Z",
        "2026-08-17T14:40:00Z",
        true,
        true,
    );
    // Missing source file
    insert_session(
        &conn,
        "claude",
        "s-missing",
        "/p",
        "2026-08-17T10:00:00Z",
        "2026-08-17T14:30:00Z",
        false,
        true,
    );
    // Subagent (non-top-level)
    insert_session(
        &conn,
        "codex",
        "s-subagent",
        "/p",
        "2026-08-17T10:00:00Z",
        "2026-08-17T14:20:00Z",
        true,
        false,
    );
    // Work-notes generated session matched by (engine, session_id)
    insert_session(
        &conn,
        "codex",
        "s-wn-id",
        "/p",
        "2026-08-17T10:00:00Z",
        "2026-08-17T14:10:00Z",
        true,
        true,
    );
    conn.execute(
        "INSERT INTO work_notes_generated_sessions(engine, session_id, work_dir, started_at, ended_at) VALUES('codex', 's-wn-id', '/tmp/other', '2026-08-17T10:00:00Z', '2026-08-17T14:10:00Z')",
        [],
    )
    .unwrap();
    // Work-notes generated session matched by dedicated work_dir (no pinned session_id)
    let work_dir = format!("/tmp/app-data/{}", crate::domain::WORK_NOTES_ENGINE_DIR);
    insert_session(
        &conn,
        "claude",
        "s-wn-dir",
        &work_dir,
        "2026-08-17T10:00:00Z",
        "2026-08-17T14:00:00Z",
        true,
        true,
    );
    conn.execute(
        "INSERT INTO work_notes_generated_sessions(engine, session_id, work_dir, started_at, ended_at) VALUES('claude', '', ?1, '2026-08-17T10:00:00Z', '2026-08-17T14:00:00Z')",
        rusqlite::params![work_dir],
    )
    .unwrap();

    assert_eq!(
        crate::conversation::latest_openable_session(&conn).unwrap(),
        None
    );
    assert_eq!(
        crate::tray::resolve_recent_conversation_target(&conn).unwrap(),
        crate::domain::TrayNavigationTarget::ConversationCatalog
    );
}

#[test]
fn latest_openable_session_orders_by_ended_or_started_and_scans_past_work_notes_batches() {
    let conn = store::open_memory().unwrap();

    // Older eligible session
    insert_session(
        &conn,
        "codex",
        "s-older",
        "/repo-a",
        "2026-08-17T08:00:00Z",
        "2026-08-17T09:00:00Z",
        true,
        true,
    );
    // Newer eligible session with empty ended_at -> falls back to started_at
    insert_session(
        &conn,
        "claude",
        "s-no-end",
        "/repo-b",
        "2026-08-17T10:30:00Z",
        "",
        true,
        true,
    );
    // Newer ineligible rows: bodyless & unavailable
    insert_session(
        &conn,
        "warp",
        "s-warp-top",
        "/repo-c",
        "2026-08-17T16:00:00Z",
        "2026-08-17T16:05:00Z",
        true,
        true,
    );
    insert_session(
        &conn,
        "claude",
        "s-unavail-top",
        "/repo-c",
        "2026-08-17T15:00:00Z",
        "2026-08-17T15:05:00Z",
        false,
        true,
    );
    // 35 newer work-notes generated sessions (exceeds batch size 32)
    for i in 0..35 {
        let sid = format!("s-wn-{i:02}");
        let ts = format!("2026-08-17T12:{i:02}:00Z");
        insert_session(&conn, "codex", &sid, "/repo-wn", &ts, &ts, true, true);
        conn.execute(
            "INSERT INTO work_notes_generated_sessions(engine, session_id, work_dir, started_at, ended_at) VALUES('codex', ?1, '', ?2, ?2)",
            rusqlite::params![sid, ts],
        )
        .unwrap();
    }

    let picked = crate::conversation::latest_openable_session(&conn)
        .unwrap()
        .expect("should scan past >32 generated sessions and pick s-no-end");
    assert_eq!(picked.source, "claude");
    assert_eq!(picked.session_id, "s-no-end");
    assert_eq!(
        crate::tray::resolve_recent_conversation_target(&conn).unwrap(),
        crate::domain::TrayNavigationTarget::ConversationDetail {
            source: "claude".to_string(),
            session_id: "s-no-end".to_string(),
        }
    );

    // Inserting an even newer eligible session with explicit ended_at takes precedence
    insert_session(
        &conn,
        "codex",
        "s-newest",
        "/repo-d",
        "2026-08-17T10:00:00Z",
        "2026-08-17T11:00:00Z",
        true,
        true,
    );
    assert_eq!(
        crate::tray::resolve_recent_conversation_target(&conn).unwrap(),
        crate::domain::TrayNavigationTarget::ConversationDetail {
            source: "codex".to_string(),
            session_id: "s-newest".to_string(),
        }
    );
}
