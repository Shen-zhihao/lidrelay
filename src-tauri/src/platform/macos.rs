use std::process::Command;

unsafe extern "C" {
    fn relaynest_has_lid() -> bool;
    fn relaynest_lid_status() -> i32;
    fn relaynest_sync_lid(enabled: bool, active: bool);
    fn relaynest_register_lid() -> i32;
    fn relaynest_open_lid_settings();
    fn relaynest_set_awake(active: bool, display: bool) -> bool;
    fn relaynest_battery() -> i32;
    fn relaynest_set_login(enabled: bool) -> bool;
    fn relaynest_shutdown();
}

// The Rust actor schedules these calls on the main thread. Swift owns the
// process-wide IOKit assertions and the XPC connection to the bundled helper.
pub fn has_lid() -> bool {
    unsafe { relaynest_has_lid() }
}

pub fn lid_status() -> String {
    let status = match unsafe { relaynest_lid_status() } {
        0 => "合盖保活已关闭。",
        1 => "此 Mac 不支持合盖保活。",
        2 => "此版本无法启用合盖保活。",
        3 => "请在系统设置中允许续流在后台运行。",
        4 => "将在保活会话启动时生效。",
        5 => "正在启用合盖保活。",
        6 => "合盖保活已生效。",
        7 => "电池电量低于 20%，合盖保活已暂停。",
        8 => "暂时无法恢复系统睡眠，正在重试。",
        9 => "Mac 温度过高，合盖保活已暂停。",
        _ => "合盖保活暂不可用。",
    };
    status.into()
}

pub fn sync_lid(enabled: bool, active: bool) {
    unsafe { relaynest_sync_lid(enabled, active) }
}

pub fn register_lid() -> Result<(), String> {
    match unsafe { relaynest_register_lid() } {
        0 => Ok(()),
        1 => Err("此 Mac 不支持合盖保活。".into()),
        2 => Err("此版本无法启用合盖保活。".into()),
        _ => Err("合盖保活暂不可用，请稍后重试。".into()),
    }
}

pub fn open_lid_settings() {
    unsafe { relaynest_open_lid_settings() }
}

pub fn set_awake(active: bool, display: bool) -> Result<(), String> {
    if unsafe { relaynest_set_awake(active, display) } {
        Ok(())
    } else {
        Err("无法更改系统保活状态。".into())
    }
}

pub fn battery() -> Option<u8> {
    u8::try_from(unsafe { relaynest_battery() })
        .ok()
        .filter(|percent| *percent <= 100)
}

pub fn display_off() -> Result<(), String> {
    system_action("/usr/bin/pmset", "displaysleepnow", "暂时无法关闭显示器。")
}

pub fn screensaver() -> Result<(), String> {
    system_action(
        "/usr/bin/open",
        "/System/Library/CoreServices/ScreenSaverEngine.app",
        "暂时无法启动屏幕保护程序。",
    )
}

pub fn set_login(enabled: bool) -> Result<(), String> {
    if unsafe { relaynest_set_login(enabled) } {
        Ok(())
    } else {
        Err("无法更改开机启动设置。".into())
    }
}

pub fn shutdown() {
    unsafe { relaynest_shutdown() }
}

fn system_action(path: &str, argument: &str, failure: &str) -> Result<(), String> {
    Command::new(path)
        .arg(argument)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|_| ())
        .ok_or_else(|| failure.into())
}
