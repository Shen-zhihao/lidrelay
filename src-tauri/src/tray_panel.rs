use std::cell::Cell;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Monitor, Rect, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

const LABEL: &str = "tray-panel";
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 358.0;
const GAP: f64 = 8.0;

unsafe extern "C" {
    fn relaynest_menu_bar_bottom(x: f64, y: f64) -> f64;
    fn relaynest_position_menu_panel(window: *mut std::ffi::c_void, x: f64, y: f64) -> bool;
}

thread_local! {
    // Tauri dispatches both window and tray events on the main thread.
    static PLACEMENT: Cell<Option<Placement>> = const { Cell::new(None) };
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let panel = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("续流")
        .inner_size(WIDTH, HEIGHT)
        .visible(false)
        .focused(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .accept_first_mouse(true)
        .build()?;

    let app = app.clone();
    panel.on_window_event(move |event| {
        if matches!(event, WindowEvent::Focused(false)) {
            // The tray click can take focus from the panel before its mouse-up
            // event arrives. Let the click close the still-visible panel.
            let pointer_on_tray = PLACEMENT.get().is_some_and(|placement| {
                logical_cursor(&app).is_some_and(|cursor| placement.anchor.contains(cursor))
            });
            if !pointer_on_tray {
                hide(&app);
            }
        }
    });
    Ok(())
}

pub fn toggle(app: &AppHandle, rect: Rect) {
    if let Some(panel) = app.get_webview_window(LABEL)
        && let Err(error) = toggle_panel(app, &panel, rect)
    {
        eprintln!("无法切换菜单栏面板：{error}");
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(panel) = app.get_webview_window(LABEL)
        && let Err(error) = panel.hide()
    {
        eprintln!("无法关闭菜单栏面板：{error}");
    }
    PLACEMENT.set(None);
}

pub fn follow(app: &AppHandle, rect: Rect) {
    if let Some(previous) = PLACEMENT.get()
        && (previous.rect.position != rect.position || previous.rect.size != rect.size)
        && let Some(panel) = app.get_webview_window(LABEL)
        && matches!(panel.is_visible(), Ok(true))
        && let Err(error) = position_panel(app, &panel, rect, Some(previous.anchor.center()))
    {
        eprintln!("无法调整菜单栏面板位置：{error}");
    }
}

fn toggle_panel(app: &AppHandle, panel: &WebviewWindow, rect: Rect) -> tauri::Result<()> {
    if panel.is_visible()? {
        hide(app);
        return Ok(());
    }

    position_panel(app, panel, rect, logical_cursor(app))?;
    if let Err(error) = panel.show().and_then(|()| panel.set_focus()) {
        hide(app);
        return Err(error);
    }
    Ok(())
}

fn position_panel(
    app: &AppHandle,
    panel: &WebviewWindow,
    rect: Rect,
    reference: Option<LogicalPosition<f64>>,
) -> tauri::Result<()> {
    let monitors = app.available_monitors()?;
    let located = monitors
        .iter()
        .filter_map(|monitor| {
            let scale = monitor.scale_factor();
            let anchor = tray_bounds(rect, scale);
            let bounds = Bounds::from_geometry(
                monitor.position().to_logical(scale),
                monitor.size().to_logical(scale),
            );
            bounds
                .contains(anchor.center())
                .then_some((monitor, anchor))
        })
        .min_by(|(_, first), (_, second)| {
            distance_to_reference(*first, reference)
                .total_cmp(&distance_to_reference(*second, reference))
        });
    let fallback;
    let (monitor, anchor) = if let Some(located) = located {
        located
    } else {
        fallback = if let Some(point) = reference {
            app.monitor_from_point(point.x, point.y)?
        } else {
            None
        };
        let Some(monitor) = fallback.as_ref().or_else(|| monitors.first()) else {
            return Ok(());
        };
        (monitor, tray_bounds(rect, monitor.scale_factor()))
    };

    let bounds = panel_bounds(anchor, work_area(monitor, anchor));
    let previous = PLACEMENT.get().map(|placement| placement.bounds);
    let size = LogicalSize::new(bounds.width, bounds.height);
    if previous
        .is_none_or(|previous| previous.width != bounds.width || previous.height != bounds.height)
    {
        panel.set_size(size)?;
    }
    if previous.is_none_or(|previous| previous.x != bounds.x || previous.y != bounds.y) {
        let window = panel.ns_window()?;
        // Use AppKit's menu-window level and logical coordinates for this panel.
        if !unsafe { relaynest_position_menu_panel(window, bounds.x, bounds.y) } {
            panel.set_position(LogicalPosition::new(bounds.x, bounds.y))?;
        }
    }
    PLACEMENT.set(Some(Placement {
        rect,
        anchor,
        bounds,
    }));
    Ok(())
}

fn logical_cursor(app: &AppHandle) -> Option<LogicalPosition<f64>> {
    // Tao's global cursor uses the primary monitor's backing scale, even
    // when the pointer is over another display. The tray rect uses its own.
    let primary = app.primary_monitor().ok().flatten()?;
    Some(
        app.cursor_position()
            .ok()?
            .to_logical(primary.scale_factor()),
    )
}

fn tray_bounds(rect: Rect, scale: f64) -> Bounds {
    Bounds::from_geometry(rect.position.to_logical(scale), rect.size.to_logical(scale))
}

fn work_area(monitor: &Monitor, anchor: Bounds) -> Bounds {
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let mut bounds =
        Bounds::from_geometry(area.position.to_logical(scale), area.size.to_logical(scale));
    let center = anchor.center();
    // AppKit supplies the menu bar's edge in the same logical coordinates.
    let top = unsafe { relaynest_menu_bar_bottom(center.x, center.y) };
    if top.is_finite() && top < bounds.y + bounds.height {
        bounds.height += bounds.y - top;
        bounds.y = top;
    }
    bounds
}

fn distance_to_reference(rect: Bounds, reference: Option<LogicalPosition<f64>>) -> f64 {
    reference.map_or(0.0, |point| {
        let center = rect.center();
        (center.x - point.x).hypot(center.y - point.y)
    })
}

fn panel_bounds(anchor: Bounds, area: Bounds) -> Bounds {
    let horizontal_margin = GAP.min(((area.width - 1.0) / 2.0).max(0.0));
    let width = WIDTH.min(area.width - 2.0 * horizontal_margin);
    let height = HEIGHT.min(area.height);
    let left = area.x + horizontal_margin;
    let top = area.y;
    let right = area.x + area.width - horizontal_margin;
    let bottom = area.y + area.height;
    // The native status-item window may extend slightly below the visible menu bar.
    let below = if anchor.y < top {
        top
    } else {
        anchor.y + anchor.height
    };
    let above = anchor.y - height;
    let room_below = bottom - below;
    let room_above = anchor.y - top;
    let y = if room_below >= height || room_below >= room_above {
        below
    } else {
        above
    };
    Bounds::new(
        (anchor.center().x - width / 2.0).clamp(left, (right - width).max(left)),
        y.clamp(top, (bottom - height).max(top)),
        width,
        height,
    )
}

#[derive(Clone, Copy)]
struct Placement {
    rect: Rect,
    anchor: Bounds,
    bounds: Bounds,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Bounds {
    fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn from_geometry(position: LogicalPosition<f64>, size: LogicalSize<f64>) -> Self {
        Self::new(position.x, position.y, size.width, size.height)
    }

    fn center(self) -> LogicalPosition<f64> {
        LogicalPosition::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    fn contains(self, point: LogicalPosition<f64>) -> bool {
        (self.x..self.x + self.width).contains(&point.x)
            && (self.y..self.y + self.height).contains(&point.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_under_the_status_item_when_it_fits() {
        let anchor = Bounds::new(660.0, 0.0, 40.0, 24.0);
        let work_area = Bounds::new(0.0, 30.0, 1440.0, 820.0);
        assert_eq!(
            panel_bounds(anchor, work_area),
            Bounds::new(510.0, 30.0, 340.0, 358.0)
        );
    }

    #[test]
    fn uses_visible_menu_bar_edge_when_the_status_window_is_taller() {
        let anchor = Bounds::new(660.0, 0.0, 40.0, 34.0);
        let work_area = Bounds::new(0.0, 30.0, 1440.0, 814.0);
        assert_eq!(
            panel_bounds(anchor, work_area),
            Bounds::new(510.0, 30.0, 340.0, 358.0)
        );
    }

    #[test]
    fn stays_on_the_display_when_the_status_item_is_near_the_edge() {
        let anchor = Bounds::new(-64.0, -800.0, 40.0, 24.0);
        let work_area = Bounds::new(-1280.0, -776.0, 1280.0, 724.0);
        assert_eq!(
            panel_bounds(anchor, work_area),
            Bounds::new(-348.0, -776.0, 340.0, 358.0)
        );
    }

    #[test]
    fn places_the_panel_above_when_there_is_no_room_below() {
        let anchor = Bounds::new(320.0, 760.0, 40.0, 24.0);
        let work_area = Bounds::new(0.0, 20.0, 740.0, 760.0);
        assert_eq!(
            panel_bounds(anchor, work_area),
            Bounds::new(170.0, 402.0, 340.0, 358.0)
        );
    }

    #[test]
    fn shrinks_the_panel_to_fit_a_small_work_area() {
        let anchor = Bounds::new(450.0, 0.0, 40.0, 24.0);
        let work_area = Bounds::new(440.0, 24.0, 300.0, 330.0);
        assert_eq!(
            panel_bounds(anchor, work_area),
            Bounds::new(448.0, 24.0, 284.0, 330.0)
        );
    }

    #[test]
    fn converts_the_tray_using_the_anchor_display_scale() {
        let native_rect = tauri::Rect {
            position: tauri::PhysicalPosition::new(-120, -1600).into(),
            size: tauri::PhysicalSize::new(80, 48).into(),
        };
        assert_eq!(
            tray_bounds(native_rect, 2.0),
            Bounds::new(-60.0, -800.0, 40.0, 24.0)
        );
    }
}
