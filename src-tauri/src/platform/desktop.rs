use std::cell::RefCell;
use tauri_plugin_autostart::ManagerExt;

thread_local! {
    static HOLD: RefCell<Option<(bool, keepawake::KeepAwake)>> = const { RefCell::new(None) };
}

pub fn set_awake(active: bool, display: bool) -> Result<(), String> {
    HOLD.with_borrow_mut(|hold| {
        if !active {
            hold.take();
            return Ok(());
        }
        if hold
            .as_ref()
            .is_some_and(|(current_display, _)| *current_display == display)
        {
            return Ok(());
        }
        // Windows restores the thread's prior execution state when the guard drops.
        let previous = hold.take().map(|(display, _)| display);
        match acquire(display) {
            Ok(lease) => *hold = Some((display, lease)),
            Err(error) => {
                if let Some(previous) = previous {
                    *hold = acquire(previous).ok().map(|lease| (previous, lease));
                }
                return Err(error);
            }
        }
        Ok(())
    })
}

fn acquire(display: bool) -> Result<keepawake::KeepAwake, String> {
    keepawake::Builder::default()
        .display(display)
        .idle(true)
        .sleep(cfg!(target_os = "linux"))
        .reason("保持任务运行")
        .app_name("RelayNest")
        .app_reverse_domain("io.github.shen-zhihao.RelayNest")
        .create()
        .map_err(|error| format!("无法开启保活：{error}"))
}

pub fn has_lid() -> bool {
    false
}

pub fn lid_status() -> String {
    String::new()
}

pub fn battery() -> Option<u8> {
    None
}

pub fn sync_lid(_: bool, _: bool) {}

pub fn register_lid() -> Result<(), String> {
    Err("当前平台不支持合盖保活。".into())
}

pub fn open_lid_settings() {}

pub fn display_off() -> Result<(), String> {
    Err("当前平台不支持此操作。".into())
}

pub fn screensaver() -> Result<(), String> {
    Err("当前平台不支持此操作。".into())
}

pub fn set_login(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| format!("无法更新开机启动设置：{error}"))
}

pub fn shutdown() {
    let _ = set_awake(false, false);
}
