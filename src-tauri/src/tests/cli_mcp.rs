use serde_json::{json, Value};

use super::cli_support::{code, open_db, refresh_codex, run_stdin, scratch, seed_codex};

fn rpc(id: i64, method: &str, params: Value) -> String {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string()
}

fn lines(stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}")))
        .collect()
}

fn tool_text(message: &Value) -> &str {
    message["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or("")
}

#[test]
fn tools_list_hides_the_body_tool_until_allow_body() {
    let scratch = scratch();
    let stdin = format!(
        "{}\n{}\n{}\n{}\n",
        rpc(1, "initialize", json!({"protocolVersion":"2024-11-05"})),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        rpc(2, "tools/list", json!({})),
        rpc(
            3,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source":"codex","session_id":"sess-1","limit":1}
            })
        )
    );
    let (outcome, stdout, stderr) = run_stdin(&["mcp"], &stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let messages = lines(&stdout);
    assert_eq!(messages.len(), 3, "{stdout}");
    assert_eq!(messages[0]["result"]["serverInfo"]["name"], "mabiao");
    assert_eq!(messages[0]["result"]["protocolVersion"], "2024-11-05");
    let names: Vec<&str> = messages[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "mabiao_usage",
            "mabiao_quota",
            "mabiao_search",
            "mabiao_checkup"
        ]
    );
    assert!(!stdout.contains("mabiao_session_events") || messages[2]["result"]["isError"] == true);
    assert!(tool_text(&messages[2]).contains("--allow-body"), "{stdout}");
    assert_eq!(messages[2]["result"]["isError"], true);
}

#[test]
fn allow_body_pages_trusted_events_and_rejects_untrusted_files() {
    let scratch = scratch();
    seed_codex(
        &scratch.env.home,
        "sess-1",
        "USER-BODY-42",
        "ASSISTANT-BODY-42",
    );
    refresh_codex(&scratch.env);

    let outside = scratch.env.home.join("../outside-session.jsonl");
    let outside = outside.components().collect::<std::path::PathBuf>();
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::write(&outside, "UNTRUSTED-BODY-77\n").unwrap();
    let conn = open_db(&scratch.env);
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
         ) VALUES('codex', 'evil', 'x', '/p', 'm', '2026-09-01T00:00:00Z',
                   '2026-09-01T01:00:00Z', ?1)",
        [outside.to_string_lossy().to_string()],
    )
    .unwrap();
    drop(conn);

    let mut after: Option<u64> = None;
    let mut seen = String::new();
    for page_id in 1..=8 {
        let arguments = match after {
            Some(sequence) => {
                json!({"source":"codex","session_id":"sess-1","limit":1,"after":sequence})
            }
            None => json!({"source":"codex","session_id":"sess-1","limit":1}),
        };
        let stdin = format!(
            "{}\n",
            rpc(
                page_id,
                "tools/call",
                json!({"name":"mabiao_session_events","arguments":arguments})
            )
        );
        let (outcome, stdout, stderr) = run_stdin(&["mcp", "--allow-body"], &stdin, &scratch.env);
        assert_eq!(code(outcome), 0, "{stderr}");
        let message = &lines(&stdout)[0];
        assert_eq!(message["result"]["isError"], false, "{stdout}");
        let text = tool_text(message);
        assert!(
            !(text.contains("USER-BODY-42") && text.contains("ASSISTANT-BODY-42")),
            "一页同时出现了两段正文: {text}"
        );
        seen.push_str(text);
        let page: Value = serde_json::from_str(text).unwrap();
        let events = page["events"].as_array().unwrap();
        if events.is_empty() {
            break;
        }
        after = events.last().and_then(|event| event["sequence"].as_u64());
    }
    assert!(seen.contains("USER-BODY-42"), "{seen}");
    assert!(seen.contains("ASSISTANT-BODY-42"), "{seen}");

    let listed = run_stdin(
        &["mcp", "--allow-body"],
        &format!("{}\n", rpc(1, "tools/list", json!({}))),
        &scratch.env,
    );
    assert!(listed.1.contains("mabiao_session_events"), "{}", listed.1);

    let denied = run_stdin(
        &["mcp"],
        &format!(
            "{}\n",
            rpc(
                1,
                "tools/call",
                json!({
                    "name":"mabiao_session_events",
                    "arguments":{"source":"codex","session_id":"sess-1","limit":5}
                })
            )
        ),
        &scratch.env,
    );
    assert!(!denied.1.contains("USER-BODY-42"), "{}", denied.1);
    assert!(!denied.1.contains("ASSISTANT-BODY-42"), "{}", denied.1);

    let leaked = run_stdin(
        &["mcp", "--allow-body"],
        &format!(
            "{}\n",
            rpc(
                1,
                "tools/call",
                json!({
                    "name":"mabiao_session_events",
                    "arguments":{"source":"codex","session_id":"evil","limit":5}
                })
            )
        ),
        &scratch.env,
    );
    let combined = format!("{}{}", leaked.1, leaked.2);
    assert!(!combined.contains("UNTRUSTED-BODY-77"), "{combined}");
    assert!(
        combined.contains("扫描目录")
            || combined.contains("无法验证")
            || combined.contains("未找到"),
        "{combined}"
    );
}

#[test]
fn mabiao_search_excludes_self_for_all_eight_caller_env_vars_and_keeps_other_sources() {
    let mut scratch = scratch();
    let conn = open_db(&scratch.env);
    let sources = [
        "claude",
        "codex",
        "opencode",
        "pi",
        "cursor_agent",
        "agy",
        "hermes",
    ];
    for (idx, source) in sources.iter().enumerate() {
        let ended = format!("2026-09-01T00:0{idx}:00Z");
        conn.execute(
            "INSERT INTO conversation_sessions(
                source, session_id, title, project, model, started_at, ended_at, source_file
             ) VALUES(?1, 'shared-self-id', ?2, '/proj', 'm', '2026-09-01T00:00:00Z', ?3, '/tmp/s.jsonl')",
            rusqlite::params![source, format!("会话-{source}"), ended],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
         ) VALUES('codex', 'other-id', '其它会话', '/proj', 'm', '2026-09-01T00:00:00Z', '2026-09-01T00:09:00Z', '/tmp/o.jsonl')",
        [],
    )
    .unwrap();
    drop(conn);

    let call_search = |env: &crate::cli::Env, query: &str| -> Value {
        let stdin = format!(
            "{}\n",
            rpc(
                1,
                "tools/call",
                json!({"name":"mabiao_search","arguments":{"query":query,"limit":20}})
            )
        );
        let (outcome, stdout, stderr) = run_stdin(&["mcp"], &stdin, env);
        assert_eq!(code(outcome), 0, "{stderr}");
        let message = &lines(&stdout)[0];
        assert_eq!(message["result"]["isError"], false, "{stdout}");
        serde_json::from_str(tool_text(message)).unwrap()
    };

    // Unset env: preserves existing contract without excluded_self
    let baseline = call_search(&scratch.env, "");
    assert_eq!(baseline["total"], 8);
    assert_eq!(baseline["rows"].as_array().unwrap().len(), 8);
    assert!(baseline.get("excluded_self").is_none(), "{baseline}");

    // Whitespace-only env value is treated as unset
    scratch
        .env
        .caller_env
        .insert("CLAUDE_CODE_SESSION_ID".to_string(), "   ".to_string());
    let blank_env = call_search(&scratch.env, "");
    assert_eq!(blank_env["total"], 8);
    assert!(blank_env.get("excluded_self").is_none(), "{blank_env}");

    // All 8 known caller session env vars exclude only (source, session_id), keeping same ID on other sources
    let cases = [
        ("CLAUDE_CODE_SESSION_ID", "claude"),
        ("CODEX_THREAD_ID", "codex"),
        ("CODEX_SESSION_ID", "codex"),
        ("OPENCODE_SESSION_ID", "opencode"),
        ("PI_SESSION_ID", "pi"),
        ("CURSOR_CONVERSATION_ID", "cursor_agent"),
        ("ANTIGRAVITY_CONVERSATION_ID", "agy"),
        ("HERMES_SESSION_ID", "hermes"),
    ];
    for (env_var, expected_source) in cases {
        scratch.env.caller_env.clear();
        scratch
            .env
            .caller_env
            .insert(env_var.to_string(), "shared-self-id".to_string());
        let page = call_search(&scratch.env, "");
        assert_eq!(page["total"], 7, "{env_var}: {page}");
        let rows = page["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 7, "{env_var}: {page}");
        assert!(
            !rows.iter().any(
                |row| row["source"] == expected_source && row["session_id"] == "shared-self-id"
            ),
            "{env_var} 应排除 ({expected_source}, shared-self-id): {page}"
        );
        for other_source in sources.iter().filter(|s| **s != expected_source) {
            assert!(
                rows.iter()
                    .any(|row| row["source"] == *other_source
                        && row["session_id"] == "shared-self-id"),
                "{env_var} 不应误排除同 ID 不同来源 ({other_source}, shared-self-id): {page}"
            );
        }
        assert_eq!(
            page["excluded_self"],
            json!({
                "sessions": [{
                    "source": expected_source,
                    "session_id": "shared-self-id",
                    "env_var": env_var,
                }],
                "excluded_count": 1,
            }),
            "{env_var}: {page}"
        );
    }

    // Both CODEX_THREAD_ID and CODEX_SESSION_ID with same ID deduplicate cleanly
    scratch.env.caller_env.clear();
    scratch
        .env
        .caller_env
        .insert("CODEX_THREAD_ID".to_string(), "shared-self-id".to_string());
    scratch
        .env
        .caller_env
        .insert("CODEX_SESSION_ID".to_string(), "shared-self-id".to_string());
    let dedup = call_search(&scratch.env, "");
    assert_eq!(dedup["total"], 7);
    assert_eq!(dedup["excluded_self"]["excluded_count"], 1);
    assert_eq!(
        dedup["excluded_self"]["sessions"].as_array().unwrap().len(),
        1
    );

    // Self env var pointing to a session not matching query still reports excluded_self with excluded_count = 0
    scratch.env.caller_env.clear();
    scratch
        .env
        .caller_env
        .insert("HERMES_SESSION_ID".to_string(), "not-in-db".to_string());
    let unmatched = call_search(&scratch.env, "");
    assert_eq!(unmatched["total"], 8);
    assert_eq!(
        unmatched["excluded_self"],
        json!({
            "sessions": [{
                "source": "hermes",
                "session_id": "not-in-db",
                "env_var": "HERMES_SESSION_ID",
            }],
            "excluded_count": 0,
        })
    );
}

fn seed_claude_session(home: &std::path::Path, id: &str, user: &str, assistant: &str) {
    let lines = [
        json!({
            "type": "user",
            "sessionId": id,
            "cwd": "/w",
            "timestamp": "2026-09-01T00:00:01Z",
            "message": {"role": "user", "content": user}
        }),
        json!({
            "type": "assistant",
            "sessionId": id,
            "cwd": "/w",
            "timestamp": "2026-09-01T00:00:02Z",
            "message": {
                "role": "assistant",
                "model": "claude-sonnet-test",
                "content": [{"type": "text", "text": assistant}]
            }
        }),
    ];
    let path = home.join(format!(".claude/projects/demo/{id}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, format!("{body}\n")).unwrap();
}

#[test]
fn mabiao_session_events_excludes_self_session_and_allows_same_id_from_other_source() {
    let mut scratch = scratch();
    seed_codex(
        &scratch.env.home,
        "same-id",
        "CODEX-SELF-BODY-99",
        "CODEX-REPLY-99",
    );
    seed_claude_session(
        &scratch.env.home,
        "same-id",
        "CLAUDE-OTHER-BODY-88",
        "CLAUDE-REPLY-88",
    );
    refresh_codex(&scratch.env);
    {
        let conn = open_db(&scratch.env);
        crate::conversation::refresh_claude(&conn, &scratch.env.home).unwrap();
    }

    scratch
        .env
        .caller_env
        .insert("CODEX_SESSION_ID".to_string(), "same-id".to_string());

    // Gate check still precedes self-exclusion when --allow-body is omitted
    let denied_stdin = format!(
        "{}\n",
        rpc(
            1,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source": "codex", "session_id": "same-id"}
            })
        )
    );
    let (outcome, stdout, stderr) = run_stdin(&["mcp"], &denied_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let denied = &lines(&stdout)[0];
    assert_eq!(denied["result"]["isError"], true, "{stdout}");
    assert!(tool_text(denied).contains("--allow-body"), "{stdout}");

    // Under --allow-body, reading caller's own (codex, same-id) is excluded with excluded_self
    let (outcome, stdout, stderr) =
        run_stdin(&["mcp", "--allow-body"], &denied_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let self_msg = &lines(&stdout)[0];
    assert_eq!(self_msg["result"]["isError"], false, "{stdout}");
    assert!(!stdout.contains("CODEX-SELF-BODY-99"), "{stdout}");
    let self_page: Value = serde_json::from_str(tool_text(self_msg)).unwrap();
    assert_eq!(self_page["events"], json!([]));
    assert_eq!(self_page["has_more_before"], false);
    assert_eq!(self_page["has_more_after"], false);
    assert_eq!(self_page["total_count"], 0);
    assert_eq!(
        self_page["excluded_self"],
        json!({
            "sessions": [{
                "source": "codex",
                "session_id": "same-id",
                "env_var": "CODEX_SESSION_ID",
            }],
            "excluded_count": 1,
        })
    );

    // Same session_id under a different source (claude) is NOT excluded
    let claude_stdin = format!(
        "{}\n",
        rpc(
            2,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source": "claude", "session_id": "same-id"}
            })
        )
    );
    let (outcome, stdout, stderr) =
        run_stdin(&["mcp", "--allow-body"], &claude_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let claude_msg = &lines(&stdout)[0];
    assert_eq!(claude_msg["result"]["isError"], false, "{stdout}");
    let claude_text = tool_text(claude_msg);
    assert!(
        claude_text.contains("CLAUDE-OTHER-BODY-88"),
        "{claude_text}"
    );
    let claude_page: Value = serde_json::from_str(claude_text).unwrap();
    assert_eq!(
        claude_page["excluded_self"],
        json!({
            "sessions": [{
                "source": "codex",
                "session_id": "same-id",
                "env_var": "CODEX_SESSION_ID",
            }],
            "excluded_count": 0,
        })
    );

    // Unset caller_env restores original contract without excluded_self
    scratch.env.caller_env.clear();
    let (outcome, stdout, stderr) =
        run_stdin(&["mcp", "--allow-body"], &denied_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let restored_msg = &lines(&stdout)[0];
    assert_eq!(restored_msg["result"]["isError"], false, "{stdout}");
    let restored_text = tool_text(restored_msg);
    assert!(
        restored_text.contains("CODEX-SELF-BODY-99"),
        "{restored_text}"
    );
    let restored_page: Value = serde_json::from_str(restored_text).unwrap();
    assert!(
        restored_page.get("excluded_self").is_none(),
        "{restored_page}"
    );
}

fn seed_codex_messages(home: &std::path::Path, id: &str, messages: &[(&str, String)]) {
    let mut lines = vec![
        json!({
            "type": "session_meta",
            "timestamp": "2026-09-01T00:00:00Z",
            "payload": {"id": id, "cwd": "/w", "model_provider": "openai"}
        }),
        json!({
            "type": "turn_context",
            "timestamp": "2026-09-01T00:00:00Z",
            "payload": {"cwd": "/w", "model": "gpt-5.5"}
        }),
    ];
    for (idx, (role, text)) in messages.iter().enumerate() {
        let sec = idx + 1;
        let content_type = if *role == "user" {
            "input_text"
        } else {
            "output_text"
        };
        lines.push(json!({
            "type": "response_item",
            "timestamp": format!("2026-09-01T00:{:02}:{:02}Z", sec / 60, sec % 60),
            "payload": {
                "type": "message",
                "role": role,
                "content": [{"type": content_type, "text": text}]
            }
        }));
    }
    let path = home.join(format!(".codex/sessions/2026/09/rollout-{id}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, format!("{body}\n")).unwrap();
}

fn total_event_content_chars(page: &Value) -> usize {
    page["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| {
            event["text"]
                .as_str()
                .map_or(0, |text| text.chars().count())
                + event["name"]
                    .as_str()
                    .map_or(0, |name| name.chars().count())
        })
        .sum()
}

#[test]
fn allow_body_find_centers_window_with_six_leading_context_and_respects_budget_and_after() {
    let scratch = scratch();

    // 2 headers (seq 0, 1) + 24 messages (seq 2..=25) => 26 total events.
    // seq 2..=15 (14 messages): 1,200 chars each (~16,800 chars before hit).
    // seq 16 (msg index 14): FIRST 2-char Chinese match "鉴权" + camelCase useAuthToken.
    // seq 17..=25: trailing messages (300 chars each), with a SECOND "鉴权" at seq 22.
    let mut messages = Vec::new();
    for msg_idx in 0..24usize {
        let seq = msg_idx + 2;
        let role = if msg_idx % 2 == 0 {
            "user"
        } else {
            "assistant"
        };
        let text = if seq == 16 {
            format!(
                "事件#{seq:02} 首次命中鉴权中间件重构与 useAuthToken 校验 {}",
                "甲".repeat(300)
            )
        } else if seq == 22 {
            format!("事件#{seq:02} 二次提及鉴权 {}", "乙".repeat(260))
        } else if seq < 16 {
            format!("事件#{seq:02} 前置长文 {}", "前".repeat(1180))
        } else {
            format!("事件#{seq:02} 后续上下文 {}", "后".repeat(280))
        };
        messages.push((role, text));
    }
    seed_codex_messages(&scratch.env.home, "long-cn", &messages);
    refresh_codex(&scratch.env);

    // tools/list under --allow-body advertises find and max_chars (default 20000, max 100000)
    let list_stdin = format!("{}\n", rpc(1, "tools/list", json!({})));
    let (outcome, stdout, stderr) = run_stdin(&["mcp", "--allow-body"], &list_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let list_msg = &lines(&stdout)[0];
    let events_tool = list_msg["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "mabiao_session_events")
        .unwrap();
    let props = &events_tool["inputSchema"]["properties"];
    assert_eq!(props["find"]["type"], "string");
    assert_eq!(props["max_chars"]["type"], "integer");
    assert_eq!(props["max_chars"]["default"], 20_000);
    assert_eq!(props["max_chars"]["maximum"], 100_000);

    let call_events = |arguments: Value| -> Value {
        let stdin = format!(
            "{}\n",
            rpc(
                2,
                "tools/call",
                json!({"name": "mabiao_session_events", "arguments": arguments})
            )
        );
        let (outcome, stdout, stderr) = run_stdin(&["mcp", "--allow-body"], &stdin, &scratch.env);
        assert_eq!(code(outcome), 0, "{stderr}");
        let msg = &lines(&stdout)[0];
        assert_eq!(msg["result"]["isError"], false, "{stdout}");
        serde_json::from_str(tool_text(msg)).unwrap()
    };

    // 1. 2-char Chinese find locates FIRST hit (seq 16), keeps exact 6 leading context events (10..=15)
    //    and fits trailing context within max_chars=9000
    let found = call_events(json!({
        "source": "codex",
        "session_id": "long-cn",
        "find": "鉴权",
        "max_chars": 9000
    }));
    assert_eq!(found["total_count"], 26);
    assert_eq!(found["has_more_before"], true);
    assert_eq!(found["has_more_after"], true);
    assert_eq!(found["find"]["query"], "鉴权");
    assert_eq!(found["find"]["matched"], true);
    assert_eq!(found["find"]["match_sequence"], 16);
    assert_eq!(found["find"]["context_before"], 6);
    assert_eq!(found["window"]["max_chars"], 9000);
    let seqs: Vec<u64> = found["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ev| ev["sequence"].as_u64().unwrap())
        .collect();
    assert_eq!(seqs[0], 10, "应前留 6 条上下文 (10..=15): {seqs:?}");
    assert_eq!(&seqs[..7], &[10, 11, 12, 13, 14, 15, 16], "{seqs:?}");
    assert!(seqs.len() > 7, "命中后还应保留后续上下文: {seqs:?}");
    assert!(
        found["events"][6]["text"]
            .as_str()
            .unwrap()
            .contains("首次命中鉴权中间件重构"),
        "{found}"
    );
    let used_chars = total_event_content_chars(&found);
    assert!(used_chars <= 9000, "实际字符 {used_chars} 超过预算 9000");
    assert_eq!(found["window"]["returned_chars"], used_chars);

    // 2. Tighter max_chars where 6 leading events alone (~7,200 chars) exceed budget (3,500):
    //    hit event #16 MUST NOT be dropped, and window centers around #16 within 3,500 chars
    let tight = call_events(json!({
        "source": "codex",
        "session_id": "long-cn",
        "find": "鉴权",
        "max_chars": 3500
    }));
    let tight_seqs: Vec<u64> = tight["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ev| ev["sequence"].as_u64().unwrap())
        .collect();
    assert!(
        tight_seqs.contains(&16),
        "紧预算绝不能丢失命中事件: {tight_seqs:?}"
    );
    assert!(
        tight_seqs.iter().any(|s| *s < 16) && tight_seqs.iter().any(|s| *s > 16),
        "紧预算应在命中前后居中展开: {tight_seqs:?}"
    );
    assert!(total_event_content_chars(&tight) <= 3500);
    assert_eq!(tight["window"]["truncated"], true);

    // 3. Explicit after takes priority over find ("显式 offset 优先")
    let after_wins = call_events(json!({
        "source": "codex",
        "session_id": "long-cn",
        "after": 0,
        "find": "鉴权",
        "limit": 3
    }));
    let after_seqs: Vec<u64> = after_wins["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ev| ev["sequence"].as_u64().unwrap())
        .collect();
    assert_eq!(
        after_seqs,
        vec![1, 2, 3],
        "显式 after 应优先于 find: {after_wins}"
    );
    assert_eq!(after_wins["find"]["ignored_due_to_after"], true);
    assert!(after_wins["find"].get("matched").is_none());

    // 4. No-hit path returns empty events with find.matched == false and real total_count
    let missed = call_events(json!({
        "source": "codex",
        "session_id": "long-cn",
        "find": "绝不存在的标记词"
    }));
    assert_eq!(missed["events"], json!([]));
    assert_eq!(missed["has_more_before"], false);
    assert_eq!(missed["has_more_after"], false);
    assert_eq!(missed["total_count"], 26);
    assert_eq!(missed["find"]["query"], "绝不存在的标记词");
    assert_eq!(missed["find"]["matched"], false);

    // 5. max_chars default is 20,000 and upper bound clamps to 100,000; camelCase ADR 0038 query works
    let default_cap = call_events(json!({
        "source": "codex",
        "session_id": "long-cn",
        "find": "auth"
    }));
    assert_eq!(default_cap["find"]["matched"], true);
    assert_eq!(default_cap["find"]["match_sequence"], 16);
    assert_eq!(default_cap["window"]["max_chars"], 20_000);

    let clamped = call_events(json!({
        "source": "codex",
        "session_id": "long-cn",
        "find": "鉴权",
        "max_chars": 500_000
    }));
    assert_eq!(clamped["window"]["max_chars"], 100_000);
}

#[test]
fn allow_body_find_centers_inside_single_oversized_event_and_handles_url_encoded_chinese() {
    let scratch = scratch();
    let mut messages = Vec::new();
    for msg_idx in 0..8usize {
        let role = if msg_idx % 2 == 0 {
            "user"
        } else {
            "assistant"
        };
        messages.push((role, format!("短上下文消息 #{msg_idx:02}")));
    }
    // seq = 10 (2 headers + 8 messages): oversized 24,000-char event with match deep in the middle
    let huge_body = format!(
        "{}核心登录校验段落-https://example.com/%E9%87%8D%E6%9E%84{}",
        "前".repeat(12_000),
        "后".repeat(12_000),
    );
    messages.push(("assistant", huge_body));
    messages.push(("user", "收尾消息".to_string()));
    seed_codex_messages(&scratch.env.home, "huge-hit", &messages);
    refresh_codex(&scratch.env);

    // 2-char Chinese match deep inside a 24,000-char event (past 4KB deferred threshold and past max_chars=2000!)
    let stdin = format!(
        "{}\n",
        rpc(
            1,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {
                    "source": "codex",
                    "session_id": "huge-hit",
                    "find": "登录",
                    "max_chars": 2000
                }
            })
        )
    );
    let (outcome, stdout, stderr) = run_stdin(&["mcp", "--allow-body"], &stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let msg = &lines(&stdout)[0];
    assert_eq!(msg["result"]["isError"], false, "{stdout}");
    let page: Value = serde_json::from_str(tool_text(msg)).unwrap();
    assert_eq!(page["find"]["matched"], true);
    assert_eq!(page["find"]["match_sequence"], 10);
    assert_eq!(page["find"]["context_before"], 6);
    assert_eq!(page["window"]["truncated"], true);
    assert!(total_event_content_chars(&page) <= 2000);
    let hit_event = page["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|ev| ev["sequence"] == 10)
        .expect("应包含命中事件 seq 10");
    let hit_text = hit_event["text"].as_str().unwrap();
    assert!(
        hit_text.contains("核心登录校验段落"),
        "超长命中事件不得因头部截断丢失命中段落: {hit_text}"
    );
    assert!(
        hit_text.starts_with('…') && hit_text.ends_with('…'),
        "{hit_text}"
    );

    // ADR 0038 URL-decoded Chinese query ("重构" matches "%E9%87%8D%E6%9E%84" deep in huge event!)
    let url_stdin = format!(
        "{}\n",
        rpc(
            2,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {
                    "source": "codex",
                    "session_id": "huge-hit",
                    "find": "重构",
                    "max_chars": 1200
                }
            })
        )
    );
    let (outcome, stdout, stderr) = run_stdin(&["mcp", "--allow-body"], &url_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let url_msg = &lines(&stdout)[0];
    assert_eq!(url_msg["result"]["isError"], false, "{stdout}");
    let url_page: Value = serde_json::from_str(tool_text(url_msg)).unwrap();
    assert_eq!(url_page["find"]["matched"], true);
    assert_eq!(url_page["find"]["match_sequence"], 10);
    assert!(total_event_content_chars(&url_page) <= 1200);
    let url_hit_text = url_page["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|ev| ev["sequence"] == 10)
        .unwrap()["text"]
        .as_str()
        .unwrap();
    assert!(
        url_hit_text.contains("%E9%87%8D%E6%9E%84"),
        "URL 解码查询应居中保留原文编码片段: {url_hit_text}"
    );
}

#[test]
fn allow_body_find_handles_early_hit_untrusted_path_pending_backfill_and_readonly_writer_lock() {
    let mut scratch = scratch();
    // Hit at seq=2 (only 2 leading header events < 6)
    seed_codex_messages(
        &scratch.env.home,
        "early-hit",
        &[
            ("user", "首次提到缓存失效问题".to_string()),
            ("assistant", "已定位缓存键".to_string()),
            ("user", "长补充 ".to_string() + &"甲".repeat(800)),
            ("assistant", "长回复 ".to_string() + &"乙".repeat(800)),
        ],
    );
    // Pending-backfill session (catalog refreshed without event index)
    seed_codex_messages(
        &scratch.env.home,
        "pending-cn",
        &[
            ("user", "前置事件一".to_string()),
            ("assistant", "前置事件二".to_string()),
            ("user", "待补建会话里的登录排查".to_string()),
            ("assistant", "后续回复".to_string()),
        ],
    );
    {
        let conn = open_db(&scratch.env);
        let roots =
            crate::ingest::source_scan_dirs(&scratch.env.home, crate::domain::Source::Codex);
        crate::conversation::refresh_catalog(&conn, crate::domain::Source::Codex, &roots).unwrap();
    }

    // Untrusted path outside home must still be rejected under find
    let outside = scratch.env.home.join("../outside-find.jsonl");
    let outside = outside.components().collect::<std::path::PathBuf>();
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::write(&outside, "UNTRUSTED-FIND-CANARY\n").unwrap();
    let conn = open_db(&scratch.env);
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
         ) VALUES('codex', 'evil-find', 'x', '/p', 'm', '2026-09-01T00:00:00Z',
                   '2026-09-01T01:00:00Z', ?1)",
        [outside.to_string_lossy().to_string()],
    )
    .unwrap();
    drop(conn);

    // Pending-backfill session still finds 2-char Chinese "登录" via authoritative fallback
    let pending_stdin = format!(
        "{}\n",
        rpc(
            1,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source": "codex", "session_id": "pending-cn", "find": "登录"}
            })
        )
    );
    let (outcome, stdout, stderr) =
        run_stdin(&["mcp", "--allow-body"], &pending_stdin, &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let pending_msg = &lines(&stdout)[0];
    assert_eq!(pending_msg["result"]["isError"], false, "{stdout}");
    let pending_page: Value = serde_json::from_str(tool_text(pending_msg)).unwrap();
    assert_eq!(pending_page["find"]["matched"], true);
    assert_eq!(pending_page["find"]["match_sequence"], 4);
    assert_eq!(pending_page["find"]["context_before"], 4);
    assert_eq!(pending_page["has_more_before"], false);

    // Untrusted file is rejected and never leaks content
    let evil_stdin = format!(
        "{}\n",
        rpc(
            2,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source": "codex", "session_id": "evil-find", "find": "UNTRUSTED"}
            })
        )
    );
    let (_, evil_stdout, evil_stderr) =
        run_stdin(&["mcp", "--allow-body"], &evil_stdin, &scratch.env);
    let combined = format!("{evil_stdout}{evil_stderr}");
    assert!(!combined.contains("UNTRUSTED-FIND-CANARY"), "{combined}");
    assert_eq!(lines(&evil_stdout)[0]["result"]["isError"], true);

    // Index early-hit, then open a write lock (BEGIN IMMEDIATE) to prove full read-only snapshot path
    refresh_codex(&scratch.env);
    let writer = open_db(&scratch.env);
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    writer
        .execute(
            "INSERT INTO conversation_sessions(
                source, session_id, title, project, model, started_at, ended_at, source_file
             ) VALUES('codex', 'uncommitted', '未提交', '/p', 'm', '2026-09-02T00:00:00Z',
                       '2026-09-02T01:00:00Z', '/tmp/u.jsonl')",
            [],
        )
        .unwrap();

    scratch
        .env
        .caller_env
        .insert("CODEX_THREAD_ID".to_string(), "pending-cn".to_string());
    let readonly_stdin = format!(
        "{}\n{}\n{}\n",
        rpc(
            3,
            "tools/call",
            json!({"name": "mabiao_search", "arguments": {}})
        ),
        rpc(
            4,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source": "codex", "session_id": "early-hit", "find": "缓存"}
            })
        ),
        rpc(
            5,
            "tools/call",
            json!({
                "name": "mabiao_session_events",
                "arguments": {"source": "codex", "session_id": "early-hit", "max_chars": 900}
            })
        )
    );
    let (outcome, stdout, stderr) =
        run_stdin(&["mcp", "--allow-body"], &readonly_stdin, &scratch.env);
    writer.execute_batch("ROLLBACK").unwrap();
    assert_eq!(code(outcome), 0, "{stderr}");
    let msgs = lines(&stdout);
    assert_eq!(msgs.len(), 3, "{stdout}");

    // Search sees committed snapshot only, excludes self pending-cn
    let search_page: Value = serde_json::from_str(tool_text(&msgs[0])).unwrap();
    assert!(!stdout.contains("uncommitted"));
    assert_eq!(search_page["excluded_self"]["excluded_count"], 1);

    // Early hit at seq=2 has exact 2 leading events (< 6) and has_more_before = false
    let early_page: Value = serde_json::from_str(tool_text(&msgs[1])).unwrap();
    assert_eq!(early_page["find"]["matched"], true);
    assert_eq!(early_page["find"]["match_sequence"], 2);
    assert_eq!(early_page["find"]["context_before"], 2);
    assert_eq!(early_page["has_more_before"], false);
    assert_eq!(early_page["excluded_self"]["excluded_count"], 0);

    // Forward max_chars budget without find truncates cleanly and sets has_more_after = true
    let budgeted: Value = serde_json::from_str(tool_text(&msgs[2])).unwrap();
    assert!(total_event_content_chars(&budgeted) <= 900);
    assert_eq!(budgeted["window"]["truncated"], true);
    assert_eq!(budgeted["has_more_after"], true);
}
