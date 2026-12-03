use serde::Serialize;

use super::Io;

pub(crate) fn write_pretty(io: &mut Io, value: &impl Serialize) -> Result<(), String> {
    let text =
        serde_json::to_string_pretty(value).map_err(|error| format!("序列化失败：{error}"))?;
    io.write_stdout(text.as_bytes());
    io.write_stdout(b"\n");
    Ok(())
}

pub(crate) fn write_compact(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|error| format!("序列化失败：{error}"))
}

pub(crate) fn fmt_num(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => {
            if value.fract() == 0.0 {
                format!("{}", value as i64)
            } else {
                format!("{value}")
            }
        }
        _ => "-".to_string(),
    }
}
