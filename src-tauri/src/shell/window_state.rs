//! 主窗口尺寸、位置和最大化。多显示器越界时落到第一块可见工作区。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const MIN_VISIBLE: i32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowFrame {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn place_window(saved: WindowFrame, areas: &[WorkArea]) -> WindowFrame {
    let Some(primary) = areas.first().copied() else {
        return saved;
    };
    if saved.maximized {
        let (cx, cy) = center(saved);
        let home = areas
            .iter()
            .copied()
            .find(|area| contains(*area, cx, cy))
            .unwrap_or(primary);
        let (width, height) = clamp_size(home, saved.width, saved.height);
        return WindowFrame {
            x: home.x,
            y: home.y,
            width,
            height,
            maximized: true,
        };
    }
    if areas.iter().any(|area| overlaps(*area, saved)) {
        return saved;
    }
    let (width, height) = clamp_size(primary, saved.width, saved.height);
    WindowFrame {
        x: primary.x,
        y: primary.y,
        width,
        height,
        maximized: false,
    }
}

pub fn load_frame(path: &Path) -> Option<WindowFrame> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_frame(path: &Path, frame: &WindowFrame) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let text = serde_json::to_string(frame).map_err(|error| error.to_string())?;
    fs::write(path, text).map_err(|error| error.to_string())
}

fn center(frame: WindowFrame) -> (i32, i32) {
    (
        (frame.x as i64 + frame.width as i64 / 2) as i32,
        (frame.y as i64 + frame.height as i64 / 2) as i32,
    )
}

fn clamp_size(area: WorkArea, width: u32, height: u32) -> (u32, u32) {
    (width.min(area.width).max(1), height.min(area.height).max(1))
}

fn contains(area: WorkArea, x: i32, y: i32) -> bool {
    let (x, y) = (x as i64, y as i64);
    let left = area.x as i64;
    let top = area.y as i64;
    x >= left && y >= top && x < left + area.width as i64 && y < top + area.height as i64
}

/// 正常窗口记下外框位置和客户区尺寸。最小化或图标坐标沿用上一帧，避免把任务栏收起的位置写进文件。
pub fn next_frame(
    minimized: bool,
    outer_position: Option<(i32, i32)>,
    inner_size: Option<(u32, u32)>,
    maximized: bool,
    previous: Option<WindowFrame>,
) -> Option<WindowFrame> {
    if minimized {
        return previous;
    }
    let (x, y) = outer_position?;
    if x <= -16_000 || y <= -16_000 {
        return previous;
    }
    let (width, height) = inner_size?;
    Some(WindowFrame {
        x,
        y,
        width,
        height,
        maximized,
    })
}

fn overlaps(area: WorkArea, frame: WindowFrame) -> bool {
    let left = frame.x as i64;
    let top = frame.y as i64;
    let right = left + frame.width as i64;
    let bottom = top + frame.height as i64;
    let area_right = area.x as i64 + area.width as i64;
    let area_bottom = area.y as i64 + area.height as i64;
    let width = right.min(area_right) - left.max(area.x as i64);
    let height = bottom.min(area_bottom) - top.max(area.y as i64);
    width >= MIN_VISIBLE as i64 && height >= MIN_VISIBLE as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> WorkArea {
        WorkArea {
            x: 0,
            y: 0,
            width: 1512,
            height: 900,
        }
    }

    fn saved(x: i32, y: i32, maximized: bool) -> WindowFrame {
        WindowFrame {
            x,
            y,
            width: 1080,
            height: 700,
            maximized,
        }
    }

    #[test]
    fn minimized_or_iconic_close_keeps_the_inner_frame() {
        let previous = saved(40, 30, false);
        let kept = next_frame(
            true,
            Some((-32000, -32000)),
            Some((200, 100)),
            false,
            Some(previous),
        );
        assert_eq!(kept, Some(previous));
        let iconic = next_frame(
            false,
            Some((-32000, 40)),
            Some((900, 600)),
            false,
            Some(previous),
        );
        assert_eq!(iconic, Some(previous));
        let open = next_frame(false, Some((40, 30)), Some((1080, 700)), false, None).unwrap();
        assert_eq!((open.width, open.height), (1080, 700));
        assert_eq!((open.x, open.y), (40, 30));
    }

    #[test]
    fn keeps_a_frame_that_still_sits_on_a_monitor() {
        let frame = saved(40, 30, false);
        assert_eq!(place_window(frame, &[laptop()]), frame);
    }

    #[test]
    fn falls_back_when_the_monitor_is_gone() {
        let placed = place_window(saved(4000, 100, false), &[laptop()]);
        assert_eq!(placed.x, 0);
        assert_eq!(placed.y, 0);
        assert!(!placed.maximized);
        assert_eq!(placed.width, 1080);
    }

    #[test]
    fn a_sliver_on_the_edge_is_not_enough() {
        let frame = saved(1500, 10, false);
        let placed = place_window(frame, &[laptop()]);
        assert_eq!((placed.x, placed.y), (0, 0));
    }

    #[test]
    fn maximized_window_follows_the_monitor_that_holds_its_center() {
        let external = WorkArea {
            x: 1600,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let placed = place_window(saved(1800, 20, true), &[laptop(), external]);
        assert!(placed.maximized);
        assert_eq!((placed.x, placed.y), (external.x, external.y));
    }

    #[test]
    fn maximized_window_uses_the_primary_when_its_monitor_is_unplugged() {
        let placed = place_window(saved(4000, 20, true), &[laptop()]);
        assert!(placed.maximized);
        assert_eq!((placed.x, placed.y), (0, 0));
        assert!(placed.width <= laptop().width);
    }

    #[test]
    fn roundtrip_and_invalid_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window_state.json");
        let frame = saved(12, 8, false);
        save_frame(&path, &frame).unwrap();
        assert_eq!(load_frame(&path), Some(frame));
        fs::write(&path, "nope").unwrap();
        assert_eq!(load_frame(&path), None);
    }
}
