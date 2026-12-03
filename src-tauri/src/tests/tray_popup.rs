use crate::tray_popup::{place_popup, popup_logical_size, tray_edge, RectF, TrayEdge};

#[test]
fn popup_sits_below_a_top_tray_icon_and_stays_on_screen() {
    let tray = RectF {
        x: 1400.0,
        y: 0.0,
        w: 28.0,
        h: 22.0,
    };
    let work = RectF {
        x: 0.0,
        y: 0.0,
        w: 1512.0,
        h: 982.0,
    };
    let (x, y) = place_popup(tray, 372.0, 300.0, work, 8.0);
    assert_eq!(y, 30.0);
    assert!(x >= 8.0);
    assert!(x + 372.0 <= 1512.0 - 8.0);
}

#[test]
fn popup_flips_above_when_the_tray_is_at_the_bottom() {
    let tray = RectF {
        x: 1400.0,
        y: 960.0,
        w: 28.0,
        h: 22.0,
    };
    let work = RectF {
        x: 0.0,
        y: 0.0,
        w: 1512.0,
        h: 982.0,
    };
    let (x, y) = place_popup(tray, 372.0, 300.0, work, 8.0);
    assert_eq!(y, 652.0);
    assert!(x + 372.0 <= work.w - 8.0);
}

#[test]
fn popup_height_clamps_and_empty_state_still_has_room() {
    let empty = popup_logical_size(0, 0);
    assert_eq!(empty.0, 372.0);
    assert!(empty.1 >= 120.0);
    assert!(
        empty.1 >= 160.0,
        "empty popup should reserve room for footer quick bar, got {}",
        empty.1
    );
    assert!(empty.1 < 200.0);

    let crowded = popup_logical_size(12, 40);
    assert_eq!(crowded.1, 640.0);
}

#[test]
fn windows_taskbar_on_the_left_places_the_popup_beside_the_icon() {
    let tray = RectF {
        x: -8.0,
        y: 400.0,
        w: 40.0,
        h: 40.0,
    };
    let work = RectF {
        x: 48.0,
        y: 0.0,
        w: 1400.0,
        h: 900.0,
    };
    assert_eq!(tray_edge(tray, work), TrayEdge::Left);
    let (x, y) = place_popup(tray, 372.0, 300.0, work, 8.0);
    assert!(x >= work.x + 8.0, "{x}");
    assert!(x >= tray.x + tray.w, "{x}");
    assert!(y >= work.y);
    assert!(y + 300.0 <= work.y + work.h);
}

#[test]
fn windows_taskbar_on_the_right_places_the_popup_to_the_left() {
    let work = RectF {
        x: 0.0,
        y: 0.0,
        w: 1400.0,
        h: 900.0,
    };
    let tray = RectF {
        x: 1420.0,
        y: 400.0,
        w: 40.0,
        h: 40.0,
    };
    assert_eq!(tray_edge(tray, work), TrayEdge::Right);
    let (x, y) = place_popup(tray, 372.0, 300.0, work, 8.0);
    assert!(x + 372.0 <= tray.x, "{x}");
    assert!(y >= 8.0);
}

#[test]
fn linux_status_menu_is_the_left_click_fallback() {
    assert!(crate::tray::left_click_shows_menu("linux"));
    assert!(!crate::tray::left_click_shows_menu("windows"));
    assert!(!crate::tray::left_click_shows_menu("macos"));
}
