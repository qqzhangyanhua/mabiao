use std::path::{Path, PathBuf};

/// 手写 hex：字段路径契约。空白分隔，便于对照字段号。
///
/// `steps.metadata` = `CortexStepMetadata`
///   1 → Timestamp { 1 seconds, 2 nanos }
///   9 → ModelUsageStats { 2 input, 3 output, 4 cache_write, 5 cache_read,
///                         9 thinking, 10 response, 11 request id }
///
/// `gen_metadata.data` 包装一层后是 `ChatModelMetadata`
///   4 → 客户端估算用量（不进消耗记录；其中 11 是 request id）
///   11 → 首字等待 Duration { 1 seconds, 2 nanos }
///   12 → 流式出字时长 Duration
///   19 → 模型名
///
/// `trajectory_metadata_blob.data` 会话级元数据
///   1 → 嵌套消息 { 1 workspace URI string }
/// 字段号来自 agy 二进制 FileDescriptorProto；项目只读 #1.#1，不读 git remote。
pub fn decode_hex(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).expect("agy fixture hex"))
        .collect()
}

/// 2026-04-05T08:00:00Z = 1775376000。
/// `0a 08` = 字段 1 / Timestamp；`08 80 ad c8 ce 06` = seconds；`10 00` = nanos 0。
/// `4a 13` = 字段 9 / 19 字节用量：input 100、output 50、cache_write 7、
/// cache_read 20、thinking 30、response 20、request id `req-a`。
pub const STEP_SIX_TUPLE: &str = "\
0a 08 08 80 ad c8 ce 06 10 00 \
4a 13 10 64 18 32 20 07 28 14 48 1e 50 14 5a 05 72 65 71 2d 61";

/// 同一 request id，较小 output（10），供去重取 max。
pub const STEP_DUP_LOW: &str = "\
0a 08 08 80 ad c8 ce 06 10 00 \
4a 13 10 0a 18 0a 20 00 28 00 48 06 50 04 5a 05 72 65 71 2d 61";

/// 同一 request id，较大 output（50）。
pub const STEP_DUP_HIGH: &str = "\
0a 08 08 80 ad c8 ce 06 10 00 \
4a 13 10 50 18 32 20 03 28 0c 48 1e 50 14 5a 05 72 65 71 2d 61";

/// 不同 request id `req-b`。
pub const STEP_REQ_B: &str = "\
0a 08 08 80 ad c8 ce 06 10 00 \
4a 13 10 05 18 08 20 00 28 00 48 03 50 05 5a 05 72 65 71 2d 62";

/// 缺 input / cache：只含 output 50、thinking 30、response 20、`req-miss`。
pub const STEP_MISSING_FIELDS: &str = "\
0a 08 08 80 ad c8 ce 06 10 00 \
4a 10 18 32 48 1e 50 14 5a 08 72 65 71 2d 6d 69 73 73";

/// 字段 2 误用 length-delimited（`12 02 78 78`），其余仍可读。
pub const STEP_WRONG_WIRE: &str = "\
0a 08 08 80 ad c8 ce 06 10 00 \
4a 10 12 02 78 78 18 09 5a 08 72 65 71 2d 77 69 72 65";

/// 字段 1 声称 6 字节但立刻截断。
pub const STEP_TRUNCATED: &str = "0a 06";

/// 只有时间戳，没有字段 9 用量路径。
pub const STEP_MISSING_PATH: &str = "0a 08 08 80 ad c8 ce 06 10 00";

/// 包装字段 1 → ChatModelMetadata：字段 4 是客户端估算（input 9999），
/// 字段 19 = `gemini-3.8-flash-high`，request id 与 `STEP_SIX_TUPLE` 对齐。
pub const GEN_HIGH: &str = "\
0a 26 22 0c 10 8f 4e 18 01 5a 05 72 65 71 2d 61 \
9a 01 15 67 65 6d 69 6e 69 2d 33 2e 38 2d 66 6c 61 73 68 2d 68 69 67 68";

/// 同上，模型名为 `claude-sonnet-4-6`。
pub const GEN_CLAUDE: &str = "\
0a 22 22 0c 10 8f 4e 18 01 5a 05 72 65 71 2d 61 \
9a 01 11 63 6c 61 75 64 65 2d 73 6f 6e 6e 65 74 2d 34 2d 36";

/// 只有 request id，没有字段 19 模型名。
pub const GEN_NO_MODEL: &str = "0a 09 22 07 5a 05 72 65 71 2d 61";

/// `trajectory_metadata_blob.data`：#1.#1 = `file:///no/such/repo/AI`。
/// 字段 2 是诱饵 git remote `git@github.com:other/mabiao.git`，不得被当成项目。
pub const TRAJECTORY_URI_AI_WITH_REMOTE: &str = "\
0a 19 0a 17 66 69 6c 65 3a 2f 2f 2f 6e 6f 2f 73 75 63 68 2f 72 65 70 6f 2f 41 49 \
12 1f 67 69 74 40 67 69 74 68 75 62 2e 63 6f 6d 3a 6f 74 68 65 72 2f 6d 61 62 69 61 6f 2e 67 69 74";

/// #1.#1 = `file:///C:/Users/foo/AI`（Windows 前导斜杠写法）；路径不存在，最后一段仍是 `AI`。
pub const TRAJECTORY_URI_WINDOWS_AI: &str = "\
0a 19 0a 17 66 69 6c 65 3a 2f 2f 2f 43 3a 2f 55 73 65 72 73 2f 66 6f 6f 2f 41 49";

/// #1.#1 为空串。
pub const TRAJECTORY_EMPTY_URI: &str = "0a 02 0a 00";

/// 字段 1 声称 6 字节但立刻截断。
pub const TRAJECTORY_MALFORMED: &str = "0a 06";

/// 手写 #1.#1 workspace URI（可选字段 2 诱饵 remote）。给 canonicalize 用例拼动态路径。
pub fn trajectory_workspace_hex(uri: &str, decoy_remote: Option<&str>) -> String {
    let inner = encode_bytes_field(1, uri.as_bytes());
    let mut outer = encode_bytes_field(1, &inner);
    if let Some(remote) = decoy_remote {
        outer.extend(encode_bytes_field(2, remote.as_bytes()));
    }
    to_hex(&outer)
}

/// 拼 `steps.metadata`：字段 1 创建时间 + 字段 9 用量（2 input、3 output、9 thinking、11 request id）。
pub fn usage_step_hex(
    seconds: u64,
    request_id: &str,
    input: u64,
    output: u64,
    thinking: u64,
) -> String {
    let mut usage = encode_varint_field(2, input);
    usage.extend(encode_varint_field(3, output));
    usage.extend(encode_varint_field(9, thinking));
    usage.extend(encode_bytes_field(11, request_id.as_bytes()));
    let mut out = encode_bytes_field(1, &encode_varint_field(1, seconds));
    out.extend(encode_bytes_field(9, &usage));
    to_hex(&out)
}

/// 拼 `gen_metadata.data`：包装字段 1 → ChatModelMetadata（4 → 11 request id、
/// 11 首字等待、12 流式时长、19 模型名）。Duration 写成 `(seconds, nanos)`，零分量照 proto3 省略。
pub fn generation_hex(
    request_id: &str,
    model: &str,
    time_to_first_token: Option<(u64, u64)>,
    streaming: Option<(u64, u64)>,
) -> String {
    let mut metadata = encode_bytes_field(4, &encode_bytes_field(11, request_id.as_bytes()));
    for (field, duration) in [(11, time_to_first_token), (12, streaming)] {
        if let Some((seconds, nanos)) = duration {
            metadata.extend(encode_bytes_field(field, &encode_duration(seconds, nanos)));
        }
    }
    metadata.extend(encode_bytes_field(19, model.as_bytes()));
    to_hex(&encode_bytes_field(1, &metadata))
}

fn encode_duration(seconds: u64, nanos: u64) -> Vec<u8> {
    let mut out = Vec::new();
    if seconds != 0 {
        out.extend(encode_varint_field(1, seconds));
    }
    if nanos != 0 {
        out.extend(encode_varint_field(2, nanos));
    }
    out
}

fn encode_varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
    out
}

fn encode_bytes_field(field: u32, payload: &[u8]) -> Vec<u8> {
    let tag = (u64::from(field) << 3) | 2;
    let mut out = encode_varint(tag);
    out.extend(encode_varint(payload.len() as u64));
    out.extend_from_slice(payload);
    out
}

fn encode_varint_field(field: u32, value: u64) -> Vec<u8> {
    let mut out = encode_varint(u64::from(field) << 3);
    out.extend(encode_varint(value));
    out
}

/// `step_payload`（`CortexStep`）的公共头：字段 1 步骤类型，字段 5 元数据
/// （1 → Timestamp.seconds，可选 9 → 11 request id）。
fn step_payload_head(step_type: u64, seconds: u64, request_id: Option<&str>) -> Vec<u8> {
    let mut metadata = encode_bytes_field(1, &encode_varint_field(1, seconds));
    if let Some(request_id) = request_id {
        metadata.extend(encode_bytes_field(
            9,
            &encode_bytes_field(11, request_id.as_bytes()),
        ));
    }
    let mut out = encode_varint_field(1, step_type);
    out.extend(encode_bytes_field(5, &metadata));
    out
}

/// `step_type = 14`：字段 19 → 字段 2 是用户原文。
pub fn user_input_step_payload(text: &str, seconds: u64) -> Vec<u8> {
    let mut out = step_payload_head(14, seconds, None);
    out.extend(encode_bytes_field(
        19,
        &encode_bytes_field(2, text.as_bytes()),
    ));
    out
}

/// `step_type = 15`：字段 20 → 1 回复、3 思考、7（重复）工具调用 `{1 id, 2 name, 3 参数}`。
pub fn planner_step_payload(
    response: Option<&str>,
    thinking: Option<&str>,
    tool_calls: &[(&str, &str, &str)],
    seconds: u64,
    request_id: Option<&str>,
) -> Vec<u8> {
    let mut planner = Vec::new();
    if let Some(response) = response {
        planner.extend(encode_bytes_field(1, response.as_bytes()));
    }
    if let Some(thinking) = thinking {
        planner.extend(encode_bytes_field(3, thinking.as_bytes()));
    }
    for (id, name, arguments) in tool_calls {
        let mut call = encode_bytes_field(1, id.as_bytes());
        call.extend(encode_bytes_field(2, name.as_bytes()));
        call.extend(encode_bytes_field(3, arguments.as_bytes()));
        planner.extend(encode_bytes_field(7, &call));
    }
    let mut out = step_payload_head(15, seconds, request_id);
    out.extend(encode_bytes_field(20, &planner));
    out
}

/// 工具执行步骤：本适配器不解析，只用来证明它被忽略。
pub fn opaque_tool_step_payload(seconds: u64) -> Vec<u8> {
    let mut out = step_payload_head(132, seconds, None);
    out.extend(encode_bytes_field(
        140,
        &encode_bytes_field(1, b"tool output must stay ignored"),
    ));
    out
}

/// 带 `step_type` / `step_payload` 列的会话库（真实 agy 库的形状），供对话记录测试用。
pub fn write_agy_payload_db(
    path: &Path,
    steps: &[(i64, Vec<u8>)],
    generations: &[&str],
    trajectory: Option<&str>,
) -> PathBuf {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create agy fixture dir");
    }
    let db = rusqlite::Connection::open(path).expect("open agy fixture db");
    db.execute_batch(
        r#"
        CREATE TABLE steps (
            idx INTEGER PRIMARY KEY,
            step_type INTEGER NOT NULL DEFAULT 0,
            metadata BLOB,
            step_payload BLOB
        );
        CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);
        CREATE TABLE trajectory_metadata_blob (id TEXT DEFAULT 'main' PRIMARY KEY, data BLOB);
        "#,
    )
    .expect("create agy payload fixture tables");
    for (idx, (step_type, payload)) in steps.iter().enumerate() {
        db.execute(
            "INSERT INTO steps (idx, step_type, step_payload) VALUES (?1, ?2, ?3)",
            rusqlite::params![idx as i64, step_type, payload],
        )
        .expect("insert agy payload step");
    }
    for (idx, hex) in generations.iter().enumerate() {
        db.execute(
            "INSERT INTO gen_metadata (idx, data) VALUES (?1, ?2)",
            rusqlite::params![idx as i64, decode_hex(hex)],
        )
        .expect("insert agy generation");
    }
    if let Some(hex) = trajectory {
        db.execute(
            "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?1)",
            rusqlite::params![decode_hex(hex)],
        )
        .expect("insert agy trajectory");
    }
    path.to_path_buf()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn write_agy_conversation_db(path: &Path, steps: &[&str], generations: &[&str]) -> PathBuf {
    write_agy_conversation_db_with_trajectory(path, steps, generations, None)
}

pub fn write_agy_conversation_db_with_trajectory(
    path: &Path,
    steps: &[&str],
    generations: &[&str],
    trajectory: Option<&str>,
) -> PathBuf {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create agy fixture dir");
    }
    let db = rusqlite::Connection::open(path).expect("open agy fixture db");
    db.execute_batch(
        r#"
        CREATE TABLE steps (idx INTEGER PRIMARY KEY, metadata BLOB);
        CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);
        CREATE TABLE trajectory_metadata_blob (idx INTEGER PRIMARY KEY, data BLOB);
        "#,
    )
    .expect("create agy fixture tables");
    for (idx, hex) in steps.iter().enumerate() {
        db.execute(
            "INSERT INTO steps (idx, metadata) VALUES (?1, ?2)",
            rusqlite::params![idx as i64, decode_hex(hex)],
        )
        .expect("insert agy step");
    }
    for (idx, hex) in generations.iter().enumerate() {
        db.execute(
            "INSERT INTO gen_metadata (idx, data) VALUES (?1, ?2)",
            rusqlite::params![idx as i64, decode_hex(hex)],
        )
        .expect("insert agy generation");
    }
    if let Some(hex) = trajectory {
        db.execute(
            "INSERT INTO trajectory_metadata_blob (idx, data) VALUES (0, ?1)",
            rusqlite::params![decode_hex(hex)],
        )
        .expect("insert agy trajectory");
    }
    path.to_path_buf()
}
