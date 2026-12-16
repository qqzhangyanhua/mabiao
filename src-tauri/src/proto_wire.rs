//! 无 schema 的 protobuf wire 工具：varint 与「字段号路径 → 值」。
//!
//! 官方额度与 agy Adapter 共用同一套读取，避免两套 varint 各自漂移。
//! 不引入 protobuf 运行时；形状对不上时返回 `None`，由调用方降级。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WireValue<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed64,
    Fixed32,
}

/// 从 `i` 起读一个 base-128 varint，返回 `(值, 下一字节下标)`。
///
/// 超过 10 字节或位移溢出视为畸形，返回 `None`（与原先额度模块一致）。
pub(crate) fn read_varint(buf: &[u8], mut i: usize) -> Option<(u64, usize)> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = *buf.get(i)?;
        i += 1;
        result |= u64::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some((result, i));
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

/// `read_varint` 的游标形式，给 grok gRPC 扫描用。
pub(crate) fn read_varint_from(bytes: &[u8], index: &mut usize) -> Option<u64> {
    let (value, next) = read_varint(bytes, *index)?;
    *index = next;
    Some(value)
}

pub(crate) fn next_field(buf: &[u8], i: usize) -> Option<(u64, WireValue<'_>, usize)> {
    let (tag, after_tag) = read_varint(buf, i)?;
    let field = tag >> 3;
    if field == 0 {
        return None;
    }
    match tag & 7 {
        0 => {
            let (value, next) = read_varint(buf, after_tag)?;
            Some((field, WireValue::Varint(value), next))
        }
        1 => {
            let end = after_tag.checked_add(8)?;
            let _ = buf.get(after_tag..end)?;
            Some((field, WireValue::Fixed64, end))
        }
        2 => {
            let (len, start) = read_varint(buf, after_tag)?;
            let len = usize::try_from(len).ok()?;
            let end = start.checked_add(len)?;
            let bytes = buf.get(start..end)?;
            Some((field, WireValue::Bytes(bytes), end))
        }
        5 => {
            let end = after_tag.checked_add(4)?;
            let _ = buf.get(after_tag..end)?;
            Some((field, WireValue::Fixed32, end))
        }
        _ => None,
    }
}

/// 按字段号路径取值。中间节点必须是 length-delimited 子消息；
/// 同号字段取最后一个（proto3）。路径不存在或 wire type 不符返回 `None`。
pub(crate) fn value_at_path<'a>(buf: &'a [u8], path: &[u32]) -> Option<WireValue<'a>> {
    let (first, rest) = path.split_first()?;
    let mut found = None;
    let mut i = 0;
    while i < buf.len() {
        let Some((field, value, next)) = next_field(buf, i) else {
            break;
        };
        i = next;
        if field == u64::from(*first) {
            found = Some(value);
        }
    }
    let value = found?;
    if rest.is_empty() {
        return Some(value);
    }
    match value {
        WireValue::Bytes(inner) => value_at_path(inner, rest),
        _ => None,
    }
}

pub(crate) fn varint_at_path(buf: &[u8], path: &[u32]) -> Option<u64> {
    match value_at_path(buf, path)? {
        WireValue::Varint(value) => Some(value),
        _ => None,
    }
}

pub(crate) fn bytes_at_path<'a>(buf: &'a [u8], path: &[u32]) -> Option<&'a [u8]> {
    match value_at_path(buf, path)? {
        WireValue::Bytes(bytes) => Some(bytes),
        _ => None,
    }
}

pub(crate) fn text_at_path<'a>(buf: &'a [u8], path: &[u32]) -> Option<&'a str> {
    let bytes = bytes_at_path(buf, path)?;
    let text = std::str::from_utf8(bytes).ok()?.trim();
    (!text.is_empty()).then_some(text)
}

/// 遍历顶层 length-delimited 字段，给包装消息「按形状找」用。
pub(crate) fn for_each_bytes_field(buf: &[u8], mut visit: impl FnMut(u64, &[u8])) {
    let mut i = 0;
    while i < buf.len() {
        let Some((field, value, next)) = next_field(buf, i) else {
            break;
        };
        i = next;
        if let WireValue::Bytes(bytes) = value {
            visit(field, bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut byte = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_varint_field(field: u32, v: u64, out: &mut Vec<u8>) {
        encode_varint(u64::from(field) << 3, out);
        encode_varint(v, out);
    }

    fn encode_bytes_field(field: u32, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint((u64::from(field) << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    #[test]
    fn read_varint_handles_bounds_and_malformed_inputs() {
        assert_eq!(read_varint(&[], 0), None);
        assert_eq!(read_varint(&[0x00], 0), Some((0, 1)));
        assert_eq!(read_varint(&[0x00], 1), None);
        assert_eq!(read_varint(&[0x96, 0x01], 0), Some((150, 2)));

        // u64::MAX is 10 bytes: 9x 0xff + 0x01
        let max_bytes = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];
        assert_eq!(read_varint(&max_bytes, 0), Some((u64::MAX, 10)));

        // Truncated continuation byte at EOF
        assert_eq!(read_varint(&[0x80], 0), None);
        assert_eq!(read_varint(&[0xff, 0xff], 0), None);

        // 11-byte varint overflows shift > 63
        let overlong = [0xff; 11];
        assert_eq!(read_varint(&overlong, 0), None);

        // Cursor helper advances index only on success
        let mut cursor = 0;
        assert_eq!(
            read_varint_from(&[0x96, 0x01, 0x05], &mut cursor),
            Some(150)
        );
        assert_eq!(cursor, 2);
        assert_eq!(read_varint_from(&[0x96, 0x01, 0x05], &mut cursor), Some(5));
        assert_eq!(cursor, 3);
        assert_eq!(read_varint_from(&[0x96, 0x01, 0x05], &mut cursor), None);
        assert_eq!(cursor, 3);
    }

    #[test]
    fn next_field_validates_wire_types_and_truncation() {
        // Field number 0 is invalid in protobuf
        assert_eq!(next_field(&[0x00, 0x01], 0), None);

        // Unsupported wire types 3, 4, 6, 7
        for wt in [3u8, 4, 6, 7] {
            let tag = (1u8 << 3) | wt;
            assert_eq!(next_field(&[tag, 0x00, 0x00, 0x00, 0x00], 0), None);
        }

        // Fixed64 requires 8 bytes
        let f64_tag = (2u8 << 3) | 1;
        assert_eq!(next_field(&[f64_tag, 1, 2, 3, 4, 5, 6, 7], 0), None);
        assert_eq!(
            next_field(&[f64_tag, 1, 2, 3, 4, 5, 6, 7, 8], 0),
            Some((2, WireValue::Fixed64, 9))
        );

        // Fixed32 requires 4 bytes
        let f32_tag = (3u8 << 3) | 5;
        assert_eq!(next_field(&[f32_tag, 1, 2, 3], 0), None);
        assert_eq!(
            next_field(&[f32_tag, 1, 2, 3, 4], 0),
            Some((3, WireValue::Fixed32, 5))
        );

        // Length-delimited truncated or overflowing length
        let bytes_tag = (4u8 << 3) | 2;
        assert_eq!(next_field(&[bytes_tag, 5, b'a', b'b'], 0), None);
        let mut huge_len = vec![bytes_tag];
        encode_varint(u64::MAX, &mut huge_len);
        assert_eq!(next_field(&huge_len, 0), None);
    }

    #[test]
    fn path_helpers_follow_proto3_last_wins_and_trim_text() {
        let mut inner = Vec::new();
        encode_varint_field(1, 10, &mut inner);
        encode_varint_field(1, 42, &mut inner); // proto3 last-wins
        encode_bytes_field(2, b"  claude-opus  ", &mut inner);
        encode_bytes_field(3, b"   \t\n ", &mut inner); // whitespace-only
        encode_bytes_field(4, &[0xff, 0xfe], &mut inner); // invalid UTF-8

        let mut outer = Vec::new();
        encode_bytes_field(7, &inner, &mut outer);
        // Append trailing fixed32 to verify skipper works across fields
        outer.extend_from_slice(&[(8u8 << 3) | 5, 1, 2, 3, 4]);

        assert_eq!(value_at_path(&outer, &[]), None);
        assert_eq!(varint_at_path(&outer, &[7, 1]), Some(42));
        assert_eq!(text_at_path(&outer, &[7, 2]), Some("claude-opus"));
        assert_eq!(text_at_path(&outer, &[7, 3]), None);
        assert_eq!(text_at_path(&outer, &[7, 4]), None);
        assert_eq!(
            bytes_at_path(&outer, &[7, 4]),
            Some([0xff, 0xfe].as_slice())
        );
        // Traversing through a non-bytes intermediate returns None
        assert_eq!(varint_at_path(&outer, &[7, 1, 9]), None);
        assert_eq!(varint_at_path(&outer, &[8]), None);
    }

    #[test]
    fn for_each_bytes_field_stops_gracefully_on_corrupt_tail() {
        let mut buf = Vec::new();
        encode_bytes_field(1, b"first", &mut buf);
        encode_varint_field(2, 99, &mut buf);
        encode_bytes_field(3, b"second", &mut buf);
        // Corrupt truncated bytes field at end
        buf.extend_from_slice(&[(4u8 << 3) | 2, 10, b'x']);

        let mut seen = Vec::new();
        for_each_bytes_field(&buf, |field, bytes| {
            seen.push((field, bytes.to_vec()));
        });
        assert_eq!(seen, vec![(1, b"first".to_vec()), (3, b"second".to_vec())]);
    }
}
