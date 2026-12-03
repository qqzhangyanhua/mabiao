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
