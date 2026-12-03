use std::io::BufRead;

use serde_json::{json, Value};

use crate::conversation::load_events_full;
use crate::domain::ConversationEventAnchor;

use super::readonly::with_readonly;
use super::{args, fail, usage_error, CommandError, Env, Io};

const HELP: &str = "\
用法: mabiao mcp [--allow-body]
  在标准输入输出上提供本机只读 MCP（JSON-RPC，一行一条消息）。
  默认工具：mabiao_usage、mabiao_quota、mabiao_search、mabiao_checkup。
  --allow-body 额外注册 mabiao_session_events，分页读取受信任路径上的会话事件。
";

pub(crate) const SESSION_EVENTS_TOOL: &str = "mabiao_session_events";
const PROTOCOL: &str = "2024-11-05";

pub(super) fn run(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let parsed = args::parse(raw).map_err(usage_error)?;
    if args::has(&parsed, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    args::reject_unknown(&parsed, &["help", "allow-body"]).map_err(usage_error)?;
    args::reject_rest(&parsed).map_err(usage_error)?;
    let allow_body = args::has(&parsed, "allow-body");
    if io.is_capture() {
        let stdin = io.take_stdin();
        serve(&mut std::io::Cursor::new(stdin), io, env, allow_body).map_err(fail)
    } else {
        let stdin = std::io::stdin();
        let mut lock = stdin.lock();
        serve(&mut lock, io, env, allow_body).map_err(fail)
    }
}

pub(crate) fn serve(
    input: &mut dyn BufRead,
    io: &mut Io,
    env: &Env,
    allow_body: bool,
) -> Result<(), String> {
    for line in input.lines() {
        let line = line.map_err(|error| format!("读取 MCP 输入失败：{error}"))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(line) {
            Ok(message) => handle(&message, env, allow_body),
            Err(_) => Some(rpc_error(Value::Null, -32700, "JSON 无法解析")),
        };
        if let Some(response) = response {
            io.write_stdout_text(&response.to_string());
            io.write_stdout(b"\n");
        }
    }
    Ok(())
}

fn handle(message: &Value, env: &Env, allow_body: bool) -> Option<Value> {
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let id = message.get("id").cloned()?;
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(rpc_error(id, -32600, "jsonrpc 必须是 2.0"));
    }
    let params = message.get("params");
    let result = match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools(allow_body) })),
        "tools/call" => call_tool(params, env, allow_body),
        _ => Err((-32601, "未知方法")),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => rpc_error(id, code, message),
    })
}

fn initialize(params: Option<&Value>) -> Value {
    let requested = params
        .and_then(|value| value.get("protocolVersion"))
        .and_then(Value::as_str)
        .filter(|version| *version == PROTOCOL || version.starts_with("2025-"))
        .unwrap_or(PROTOCOL);
    json!({
        "protocolVersion": requested,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "mabiao", "version": env!("CARGO_PKG_VERSION") }
    })
}

fn tools(allow_body: bool) -> Vec<Value> {
    let mut listed = vec![
        tool("mabiao_usage", "区间聚合用量与缓存省钱估算", range_schema()),
        tool(
            "mabiao_quota",
            "本机官方额度缓存",
            json!({"type":"object","properties":{"provider":{"type":"string"}}}),
        ),
        tool(
            "mabiao_search",
            "检索对话目录元数据，不含正文",
            json!({"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer"}}}),
        ),
        tool("mabiao_checkup", "会话体检", range_schema()),
    ];
    if allow_body {
        listed.push(tool(
            SESSION_EVENTS_TOOL,
            "分页读取受信任路径上的单场会话事件",
            json!({
                "type": "object",
                "properties": {
                    "source": { "type": "string" },
                    "session_id": { "type": "string" },
                    "limit": { "type": "integer" },
                    "after": { "type": "integer" }
                },
                "required": ["source", "session_id"]
            }),
        ));
    }
    listed
}

fn tool(name: &str, description: &str, schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema
    })
}

fn range_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "from": { "type": "string" },
            "to": { "type": "string" }
        }
    })
}

fn call_tool(
    params: Option<&Value>,
    env: &Env,
    allow_body: bool,
) -> Result<Value, (i32, &'static str)> {
    let params = params.ok_or((-32602, "缺少 params"))?;
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "缺少工具名"))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if name == SESSION_EVENTS_TOOL && !allow_body {
        return Ok(tool_error(
            "未启用会话正文：启动 mabiao mcp 时需要 --allow-body",
        ));
    }
    let text = match name {
        "mabiao_usage" => {
            super::stats::usage_json(env, arg(&arguments, "from"), arg(&arguments, "to"))
        }
        "mabiao_quota" => quota_text(env, arg(&arguments, "provider")),
        "mabiao_search" => super::search::page_json(
            env,
            arg(&arguments, "query"),
            arg_limit(&arguments).unwrap_or(20).clamp(1, 100),
        ),
        "mabiao_checkup" => {
            super::stats::checkup_json(env, arg(&arguments, "from"), arg(&arguments, "to"))
        }
        SESSION_EVENTS_TOOL => session_events(env, &arguments),
        _ => return Ok(tool_error("未知工具")),
    };
    match text {
        Ok(text) => Ok(tool_ok(text)),
        Err(error) => Ok(tool_error(&error)),
    }
}

fn quota_text(env: &Env, provider: Option<&str>) -> Result<String, String> {
    let providers = provider
        .map(|value| vec![value.to_string()])
        .unwrap_or_default();
    super::format::write_compact(&super::quota::cached(env, &providers)?)
}

fn session_events(env: &Env, arguments: &Value) -> Result<String, String> {
    let source = arg(arguments, "source").ok_or("缺少 source")?;
    let session_id = arg(arguments, "session_id").ok_or("缺少 session_id")?;
    let limit = arg_limit(arguments).unwrap_or(20).clamp(1, 50);
    let anchor = match arguments.get("after").and_then(Value::as_u64) {
        Some(sequence) => ConversationEventAnchor::After {
            sequence: u32::try_from(sequence).unwrap_or(u32::MAX),
        },
        None => ConversationEventAnchor::First,
    };
    if !env.db.exists() {
        return Err("未找到该对话记录".to_string());
    }
    let page = with_readonly(
        env,
        || None,
        |conn| load_events_full(conn, &env.home, source, session_id, anchor, limit).map(Some),
    )?;
    let page = page.ok_or("未找到该对话记录")?;
    super::format::write_compact(&page)
}

fn arg<'a>(arguments: &'a Value, name: &str) -> Option<&'a str> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

fn arg_limit(arguments: &Value) -> Option<u32> {
    arguments
        .get("limit")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
}

fn tool_ok(text: String) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_error(text: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": true
    })
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}
