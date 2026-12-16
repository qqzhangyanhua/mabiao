//! 用量 JSONL 的字节流截断。
//!
//! 在建成 `serde_json::Value` 之前，把单个字符串值截到 4 KiB。`data:` 图片和巨型工具结果
//! 因此不会在用量摄取里再展开一份百 MB 字符串。对话正文不走这里。

use std::io::{BufRead, BufReader};
use std::path::Path;

const MAX_STRING_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy)]
enum Step {
    Continue,
    EndLine,
}

#[derive(Clone, Copy)]
enum Mode {
    Normal,
    String {
        written: usize,
    },
    Escape {
        written: usize,
        buf: [u8; 6],
        len: u8,
    },
    Utf8 {
        written: usize,
        expect: u8,
        buf: [u8; 4],
        filled: u8,
    },
    Skip(Skip),
}

#[derive(Clone, Copy)]
enum Skip {
    Body { escaped: bool },
    Hex { left: u8 },
    Utf8 { left: u8 },
}

struct Scanner {
    out: Vec<u8>,
    mode: Mode,
    truncated: bool,
}

struct ScanOut {
    text: String,
    truncated: bool,
}

impl Scanner {
    fn new() -> Self {
        Self {
            out: Vec::with_capacity(256),
            mode: Mode::Normal,
            truncated: false,
        }
    }

    fn push(&mut self, byte: u8) -> Result<Step, String> {
        match self.mode {
            Mode::Normal => self.push_normal(byte),
            Mode::String { written } => self.push_string(byte, written),
            Mode::Escape { written, buf, len } => self.push_escape(byte, written, buf, len),
            Mode::Utf8 {
                written,
                expect,
                buf,
                filled,
            } => self.push_utf8(byte, written, expect, buf, filled),
            Mode::Skip(skip) => self.push_skip(byte, skip),
        }
    }

    fn push_normal(&mut self, byte: u8) -> Result<Step, String> {
        if byte == b'\n' {
            return Ok(Step::EndLine);
        }
        if byte == b'"' {
            self.out.push(byte);
            self.mode = Mode::String { written: 0 };
            return Ok(Step::Continue);
        }
        self.out.push(byte);
        Ok(Step::Continue)
    }

    fn push_string(&mut self, byte: u8, written: usize) -> Result<Step, String> {
        if byte == b'\n' || byte < 0x20 {
            return Err("字符串里有未转义的控制字符".to_string());
        }
        if byte == b'"' {
            self.out.push(byte);
            self.mode = Mode::Normal;
            return Ok(Step::Continue);
        }
        if byte == b'\\' {
            self.mode = Mode::Escape {
                written,
                buf: [b'\\', 0, 0, 0, 0, 0],
                len: 1,
            };
            return Ok(Step::Continue);
        }
        if byte < 0x80 {
            return self.take_string_bytes(written, &[byte]);
        }
        let width = utf8_width(byte).ok_or_else(|| "字符串里有无效的 UTF-8".to_string())?;
        if written + width as usize > MAX_STRING_BYTES {
            self.begin_skip(Skip::Utf8 { left: width - 1 });
            return Ok(Step::Continue);
        }
        self.mode = Mode::Utf8 {
            written,
            expect: width,
            buf: [byte, 0, 0, 0],
            filled: 1,
        };
        Ok(Step::Continue)
    }

    fn push_utf8(
        &mut self,
        byte: u8,
        written: usize,
        expect: u8,
        mut buf: [u8; 4],
        filled: u8,
    ) -> Result<Step, String> {
        if byte & 0b1100_0000 != 0b1000_0000 {
            return Err("字符串里有无效的 UTF-8".to_string());
        }
        buf[filled as usize] = byte;
        let filled = filled + 1;
        if filled < expect {
            self.mode = Mode::Utf8 {
                written,
                expect,
                buf,
                filled,
            };
            return Ok(Step::Continue);
        }
        self.take_string_bytes(written, &buf[..expect as usize])
    }

    fn push_escape(
        &mut self,
        byte: u8,
        written: usize,
        mut buf: [u8; 6],
        len: u8,
    ) -> Result<Step, String> {
        if byte == b'\n' || byte < 0x20 {
            return Err("字符串转义未结束".to_string());
        }
        let next = len as usize;
        if next >= buf.len() {
            return Err("字符串转义无效".to_string());
        }
        buf[next] = byte;
        let len = next + 1;
        match escape_ready(&buf[..len])? {
            EscapeReady::NeedMore => {
                self.mode = Mode::Escape {
                    written,
                    buf,
                    len: len as u8,
                };
                Ok(Step::Continue)
            }
            EscapeReady::Done => self.take_string_bytes(written, &buf[..len]),
        }
    }

    fn take_string_bytes(&mut self, written: usize, bytes: &[u8]) -> Result<Step, String> {
        if written + bytes.len() > MAX_STRING_BYTES {
            self.begin_skip(Skip::Body { escaped: false });
            return Ok(Step::Continue);
        }
        self.out.extend_from_slice(bytes);
        self.mode = Mode::String {
            written: written + bytes.len(),
        };
        Ok(Step::Continue)
    }

    fn begin_skip(&mut self, skip: Skip) {
        self.out.push(b'"');
        self.truncated = true;
        self.mode = Mode::Skip(skip);
    }

    fn push_skip(&mut self, byte: u8, skip: Skip) -> Result<Step, String> {
        if byte == b'\n' || (byte < 0x20 && !matches!(skip, Skip::Hex { .. } | Skip::Utf8 { .. })) {
            return Err("字符串里有未转义的控制字符".to_string());
        }
        match skip {
            Skip::Utf8 { left } => {
                if byte & 0b1100_0000 != 0b1000_0000 {
                    return Err("字符串里有无效的 UTF-8".to_string());
                }
                self.mode = if left <= 1 {
                    Mode::Skip(Skip::Body { escaped: false })
                } else {
                    Mode::Skip(Skip::Utf8 { left: left - 1 })
                };
                Ok(Step::Continue)
            }
            Skip::Hex { left } => {
                if !byte.is_ascii_hexdigit() {
                    return Err("字符串转义无效".to_string());
                }
                self.mode = if left <= 1 {
                    Mode::Skip(Skip::Body { escaped: false })
                } else {
                    Mode::Skip(Skip::Hex { left: left - 1 })
                };
                Ok(Step::Continue)
            }
            Skip::Body { escaped: true } => {
                if byte == b'u' {
                    self.mode = Mode::Skip(Skip::Hex { left: 4 });
                    return Ok(Step::Continue);
                }
                if !is_simple_escape(byte) {
                    return Err("字符串转义无效".to_string());
                }
                self.mode = Mode::Skip(Skip::Body { escaped: false });
                Ok(Step::Continue)
            }
            Skip::Body { escaped: false } => {
                if byte == b'\\' {
                    self.mode = Mode::Skip(Skip::Body { escaped: true });
                } else if byte == b'"' {
                    self.mode = Mode::Normal;
                }
                Ok(Step::Continue)
            }
        }
    }

    fn finish(self) -> Result<ScanOut, String> {
        if !matches!(self.mode, Mode::Normal) {
            return Err("字符串没有结束".to_string());
        }
        let text = String::from_utf8(self.out).map_err(|_| "截断结果不是 UTF-8".to_string())?;
        Ok(ScanOut {
            text,
            truncated: self.truncated,
        })
    }
}

enum EscapeReady {
    NeedMore,
    Done,
}

fn escape_ready(buf: &[u8]) -> Result<EscapeReady, String> {
    if buf.first() != Some(&b'\\') {
        return Err("字符串转义无效".to_string());
    }
    match buf.get(1) {
        None => Ok(EscapeReady::NeedMore),
        Some(b'u') => {
            if buf.len() < 6 {
                if buf.iter().skip(2).all(|byte| byte.is_ascii_hexdigit()) {
                    Ok(EscapeReady::NeedMore)
                } else {
                    Err("字符串转义无效".to_string())
                }
            } else if buf[2..6].iter().all(|byte| byte.is_ascii_hexdigit()) {
                Ok(EscapeReady::Done)
            } else {
                Err("字符串转义无效".to_string())
            }
        }
        Some(byte) if buf.len() == 2 && is_simple_escape(*byte) => Ok(EscapeReady::Done),
        Some(_) => Err("字符串转义无效".to_string()),
    }
}

fn is_simple_escape(byte: u8) -> bool {
    matches!(byte, b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't')
}

fn utf8_width(lead: u8) -> Option<u8> {
    if lead & 0b1110_0000 == 0b1100_0000 {
        Some(2)
    } else if lead & 0b1111_0000 == 0b1110_0000 {
        Some(3)
    } else if lead & 0b1111_1000 == 0b1111_0000 {
        Some(4)
    } else {
        None
    }
}

fn scan_line(bytes: &[u8]) -> Result<ScanOut, String> {
    let mut scanner = Scanner::new();
    for &byte in bytes {
        if matches!(scanner.push(byte)?, Step::EndLine) {
            break;
        }
    }
    scanner.finish()
}

/// 超长字符串截成新文本。没有超长字符串时返回 `None`，调用方继续用原行。
pub(crate) fn truncate_oversized_strings(line: &str) -> Result<Option<String>, String> {
    let scanned = scan_line(line.as_bytes())?;
    if scanned.truncated {
        Ok(Some(scanned.text))
    } else {
        Ok(None)
    }
}

pub(crate) fn value_from_usage_line(line: &str) -> Option<serde_json::Value> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // 整行长度不超过 MAX_STRING_BYTES 时，其中不可能存在超长字符串，直接交给 serde_json。
    if trimmed.len() <= MAX_STRING_BYTES {
        return serde_json::from_str(trimmed).ok();
    }
    match truncate_oversized_strings(trimmed) {
        Ok(Some(truncated)) => serde_json::from_str(&truncated).ok(),
        Ok(None) => serde_json::from_str(trimmed).ok(),
        Err(_) => None,
    }
}

enum ReadAction {
    Eof,
    Line(usize),
    More(usize),
}

pub(crate) fn read_truncated_jsonl_line<R: BufRead>(
    reader: &mut R,
) -> Result<Option<String>, String> {
    // 快路径：当前缓冲区内换行符距行首 ≤ MAX_STRING_BYTES，不可能有超长字符串，跳过逐字节状态机。
    {
        let buf = reader.fill_buf().map_err(|error| error.to_string())?;
        if buf.is_empty() {
            return Ok(None);
        }
        let limit = buf.len().min(MAX_STRING_BYTES + 1);
        if let Some(nl) = buf[..limit].iter().position(|&b| b == b'\n') {
            let line = std::str::from_utf8(&buf[..nl])
                .map_err(|_| "截断结果不是 UTF-8".to_string())?
                .to_string();
            reader.consume(nl + 1);
            return Ok(Some(line));
        }
    }

    let mut scanner = Scanner::new();
    let mut saw_byte = false;
    loop {
        let action = {
            let buf = reader.fill_buf().map_err(|error| error.to_string())?;
            if buf.is_empty() {
                ReadAction::Eof
            } else {
                let mut end_at = None;
                for (index, &byte) in buf.iter().enumerate() {
                    saw_byte = true;
                    if matches!(scanner.push(byte)?, Step::EndLine) {
                        end_at = Some(index + 1);
                        break;
                    }
                }
                match end_at {
                    Some(used) => ReadAction::Line(used),
                    None => ReadAction::More(buf.len()),
                }
            }
        };
        match action {
            ReadAction::Eof => {
                if !saw_byte {
                    return Ok(None);
                }
                return scanner.finish().map(|scanned| Some(scanned.text));
            }
            ReadAction::Line(used) => {
                reader.consume(used);
                return scanner.finish().map(|scanned| Some(scanned.text));
            }
            ReadAction::More(len) => reader.consume(len),
        }
    }
}

pub(crate) fn validate_reader<R: BufRead>(mut reader: R) -> Result<(), String> {
    let mut index = 0usize;
    loop {
        match read_truncated_jsonl_line(&mut reader) {
            Ok(None) => return Ok(()),
            Ok(Some(line)) => {
                index += 1;
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                serde_json::from_str::<serde::de::IgnoredAny>(line)
                    .map_err(|error| format!("第 {index} 行 JSON 无效：{error}"))?;
            }
            Err(error) => {
                let kind = if error.starts_with("字符串") || error.starts_with("截断结果") {
                    "JSON 无效"
                } else {
                    "读取失败"
                };
                return Err(format!("第 {} 行 {kind}：{error}", index + 1));
            }
        }
    }
}

/// 用量解析用的按行读取：超长字符串在进入行缓冲区之前就被丢掉。
pub(crate) fn open_usage_jsonl_lines(path: &Path) -> Box<dyn Iterator<Item = String>> {
    let Ok(file) = std::fs::File::open(path) else {
        return Box::new(std::iter::empty());
    };
    Box::new(UsageLines {
        reader: BufReader::with_capacity(64 * 1024, file),
        done: false,
    })
}

struct UsageLines<R> {
    reader: R,
    done: bool,
}

impl<R: BufRead> Iterator for UsageLines<R> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        if self.done {
            return None;
        }
        match read_truncated_jsonl_line(&mut self.reader) {
            Ok(Some(line)) => Some(line),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(_) => {
                self.done = true;
                None
            }
        }
    }
}
