//! VS Code `objectMutationLog`：kind 0 替换整场会话，kind 1 按路径赋值，
//! kind 2 先截断再追加，kind 3 删除对象键或把数组下标写成 null。

use serde_json::Value;

pub(super) fn snapshot_from_text(content: &str) -> Option<Value> {
    let lines: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.iter().any(|line| line_is_log_entry(line)) {
        return replay_log(&lines);
    }
    session_value(serde_json::from_str(content.trim()).ok()?)
}

fn line_is_log_entry(line: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    value.get("kind").and_then(json_kind).is_some()
        || (value.get("kind").is_none() && value.get("requests").is_some())
}

fn session_value(value: Value) -> Option<Value> {
    if value.get("kind").and_then(json_kind) == Some(0) {
        return take_initial(value);
    }
    (value.get("requests").is_some() && value.is_object()).then_some(value)
}

fn replay_log(lines: &[&str]) -> Option<Value> {
    let mut state = None;
    for line in lines {
        let Ok(mut entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let kind = entry.get("kind").and_then(json_kind);
        match kind {
            Some(0) => state = take_initial(entry),
            None => {
                if entry.get("requests").is_some() {
                    state = Some(entry);
                }
            }
            Some(1) => {
                if let Some(state) = state.as_mut() {
                    let path = take_path(&mut entry);
                    let value = take_field(&mut entry, "v");
                    apply_set(state, &path, value, false);
                }
            }
            Some(2) => {
                if let Some(state) = state.as_mut() {
                    let path = take_path(&mut entry);
                    let start = entry.get("i").and_then(json_kind);
                    let values = entry.get_mut("v").map(std::mem::take);
                    apply_push(state, &path, values, start);
                }
            }
            Some(3) => {
                if let Some(state) = state.as_mut() {
                    let path = take_path(&mut entry);
                    apply_set(state, &path, Value::Null, true);
                }
            }
            _ => {}
        }
    }
    state.filter(Value::is_object)
}

fn take_initial(mut value: Value) -> Option<Value> {
    if value.get("v").is_some_and(Value::is_object) {
        return value.get_mut("v").map(std::mem::take);
    }
    None
}

fn take_path(entry: &mut Value) -> Vec<Value> {
    entry
        .get_mut("k")
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .unwrap_or_default()
}

fn take_field(entry: &mut Value, key: &str) -> Value {
    entry
        .get_mut(key)
        .map(std::mem::take)
        .unwrap_or(Value::Null)
}

fn apply_set(state: &mut Value, path: &[Value], value: Value, delete: bool) {
    if path.is_empty() {
        return;
    }
    let Some(parent) = descend(state, &path[..path.len() - 1]) else {
        return;
    };
    let Some(key) = path.last().and_then(path_key) else {
        return;
    };
    match key {
        PathKey::Name(name) => {
            let Some(map) = parent.as_object_mut() else {
                return;
            };
            if delete {
                map.remove(&name);
            } else {
                map.insert(name, value);
            }
        }
        PathKey::Index(index) => match parent {
            Value::Array(items) if index < items.len() => {
                if delete {
                    items[index] = Value::Null;
                } else {
                    items[index] = value;
                }
            }
            Value::Object(map) => {
                let name = index.to_string();
                if delete {
                    map.remove(&name);
                } else {
                    map.insert(name, value);
                }
            }
            _ => {}
        },
    }
}

/// `i` 有值时先把数组截到该下标，再追加 `v`。和 VS Code `objectMutationLog` 的 Push 一致。
fn apply_push(state: &mut Value, path: &[Value], values: Option<Value>, start: Option<i64>) {
    if path.is_empty() {
        return;
    }
    let Some(parent) = descend(state, &path[..path.len() - 1]) else {
        return;
    };
    let Some(key) = path.last().and_then(path_key) else {
        return;
    };
    let Some(items) = array_slot(parent, key) else {
        return;
    };
    if let Some(start) = start.and_then(|index| usize::try_from(index).ok()) {
        if start <= items.len() {
            items.truncate(start);
        }
    }
    if let Some(Value::Array(extra)) = values {
        items.extend(extra);
    }
}

fn array_slot(parent: &mut Value, key: PathKey) -> Option<&mut Vec<Value>> {
    let slot = match key {
        PathKey::Name(name) => {
            let map = parent.as_object_mut()?;
            map.entry(name).or_insert_with(|| Value::Array(Vec::new()))
        }
        PathKey::Index(index) => match parent {
            Value::Array(items) => items.get_mut(index)?,
            Value::Object(map) => map
                .entry(index.to_string())
                .or_insert_with(|| Value::Array(Vec::new())),
            _ => return None,
        },
    };
    if !slot.is_array() {
        *slot = Value::Array(Vec::new());
    }
    slot.as_array_mut()
}

fn descend<'a>(current: &'a mut Value, path: &[Value]) -> Option<&'a mut Value> {
    if path.is_empty() {
        return Some(current);
    }
    let next = child_mut(current, &path[0])?;
    descend(next, &path[1..])
}

fn child_mut<'a>(current: &'a mut Value, key: &Value) -> Option<&'a mut Value> {
    match path_key(key)? {
        PathKey::Name(name) => current.get_mut(name),
        PathKey::Index(index) => match current {
            Value::Array(items) => items.get_mut(index),
            Value::Object(map) => map.get_mut(&index.to_string()),
            _ => None,
        },
    }
}

enum PathKey {
    Name(String),
    Index(usize),
}

fn path_key(value: &Value) -> Option<PathKey> {
    if let Some(name) = value.as_str() {
        return Some(PathKey::Name(name.to_string()));
    }
    json_kind(value)
        .and_then(|number| usize::try_from(number).ok())
        .map(PathKey::Index)
}

fn json_kind(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().map(|n| n as i64))
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}
