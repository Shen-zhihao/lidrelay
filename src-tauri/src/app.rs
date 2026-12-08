use crate::gateway::{
    GatewayController, commands as gateway_commands, credentials::SystemCredentialStore,
};
use crate::platform;
use crate::session::Session;
use crate::settings::{self, Appearance, IconStyle, Settings};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Theme, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const TRAY: &str = "relaynest";
const STATE_CHANGED: &str = "state-changed";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    keep_awake: bool,
    lid: bool,
    display_off: bool,
    screensaver: bool,
    battery: bool,
    dock: bool,
    login: bool,
    hotkey: bool,
    tray_countdown: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    active: bool,
    remaining_seconds: Option<u64>,
    duration_seconds: Option<u64>,
    settings: Settings,
    capabilities: Capabilities,
    lid_status: String,
}

struct Model {
    settings: Settings,
    session: Option<Session>,
}

impl Model {
    fn refresh(&mut self, now: Instant) {
        if self.session.is_some() {
            let threshold = self.settings.battery_threshold;
            let low = threshold > 0 && platform::battery().is_some_and(|level| level < threshold);
            if low
                || self
                    .session
                    .as_ref()
                    .is_some_and(|session| session.expired(now))
            {
                self.stop();
            }
        }
        platform::sync_lid(
            self.settings.stay_awake_with_lid_closed,
            self.session.is_some(),
        );
    }

    fn start(&mut self, seconds: Option<u64>, now: Instant) -> Result<(), String> {
        let session = Session::new(seconds, now)?;
        let threshold = self.settings.battery_threshold;
        if threshold > 0 && platform::battery().is_some_and(|level| level < threshold) {
            return Err("电量低于保活阈值。".into());
        }
        platform::set_awake(true, self.settings.keep_display_awake)?;
        self.session = Some(session);
        platform::sync_lid(self.settings.stay_awake_with_lid_closed, true);
        Ok(())
    }

    fn stop(&mut self) {
        self.session = None;
        let _ = platform::set_awake(false, false);
        platform::sync_lid(self.settings.stay_awake_with_lid_closed, false);
    }

    fn snapshot(&self, now: Instant) -> Snapshot {
        Snapshot {
            active: self.session.is_some(),
            remaining_seconds: self
                .session
                .as_ref()
                .and_then(|session| session.remaining(now)),
            duration_seconds: self.session.as_ref().and_then(Session::duration_seconds),
            settings: self.settings.clone(),
            capabilities: Capabilities {
                keep_awake: true,
                lid: platform::has_lid(),
                display_off: cfg!(target_os = "macos"),
                screensaver: cfg!(target_os = "macos"),
                battery: cfg!(target_os = "macos"),
                dock: cfg!(target_os = "macos"),
                login: true,
                hotkey: true,
                tray_countdown: cfg!(target_os = "macos"),
            },
            lid_status: platform::lid_status(),
        }
    }
}

struct Controller {
    model: Mutex<Model>,
    settings_path: PathBuf,
}

impl Controller {
    fn model(&self) -> Result<MutexGuard<'_, Model>, String> {
        self.model.lock().map_err(|_| "无法读取保活状态。".into())
    }
}

fn tray_icon(style: IconStyle) -> tauri::Result<Image<'static>> {
    #[cfg(target_os = "macos")]
    let bytes: &[u8] = match style {
        IconStyle::Lid => include_bytes!("../icons/tray-lid.png"),
        IconStyle::Play => include_bytes!("../icons/tray-play.png"),
        IconStyle::Pulse => include_bytes!("../icons/tray-pulse.png"),
    };
    #[cfg(not(target_os = "macos"))]
    let bytes: &[u8] = match style {
        IconStyle::Lid => include_bytes!("../icons/tray-lid-color.png"),
        IconStyle::Play => include_bytes!("../icons/tray-play-color.png"),
        IconStyle::Pulse => include_bytes!("../icons/tray-pulse-color.png"),
    };
    Image::from_bytes(bytes)
}

fn publish(app: &AppHandle, snapshot: &Snapshot) {
    #[cfg(target_os = "macos")]
    if let Some(tray) = app.tray_by_id(TRAY) {
        let title = if snapshot.active && snapshot.settings.show_countdown {
            Some(match snapshot.remaining_seconds {
                None => "∞".into(),
                Some(seconds) => countdown(seconds, snapshot.settings.hide_countdown_seconds),
            })
        } else {
            None
        };
        let _ = tray.set_title(title);
        if let Ok(Some(rect)) = tray.rect() {
            crate::tray_panel::follow(app, rect);
        }
    }
    let _ = app.emit(STATE_CHANGED, snapshot);
}

#[cfg(target_os = "macos")]
fn countdown(seconds: u64, hide_seconds: bool) -> String {
    if hide_seconds {
        let minutes = seconds.div_ceil(60);
        return format!("{:02}:{:02}", minutes / 60, minutes % 60);
    }
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

#[tauri::command]
fn get_state(controller: State<'_, Controller>) -> Result<Snapshot, String> {
    Ok(controller.model()?.snapshot(Instant::now()))
}

#[tauri::command]
fn start_session(
    app: AppHandle,
    controller: State<'_, Controller>,
    duration_seconds: Option<u64>,
) -> Result<Snapshot, String> {
    let now = Instant::now();
    let snapshot = {
        let mut model = controller.model()?;
        model.start(duration_seconds, now)?;
        model.snapshot(now)
    };
    publish(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn stop_session(app: AppHandle, controller: State<'_, Controller>) -> Result<Snapshot, String> {
    let snapshot = {
        let mut model = controller.model()?;
        model.stop();
        model.snapshot(Instant::now())
    };
    publish(&app, &snapshot);
    Ok(snapshot)
}

fn parse_hotkey(value: &str) -> Result<Option<Shortcut>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    let shortcut: Shortcut = value.parse().map_err(|_| "无法识别此快捷键。")?;
    if shortcut.mods.is_empty() || shortcut.mods == tauri_plugin_global_shortcut::Modifiers::SHIFT {
        return Err("全局快捷键需包含 Command、Control、Alt 或 Super。".into());
    }
    Ok(Some(shortcut))
}

fn set_login(app: &AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        platform::set_login(enabled)
    }
    #[cfg(not(target_os = "macos"))]
    platform::set_login(app, enabled)
}

fn apply_appearance(app: &AppHandle, settings: &Settings) {
    app.set_theme(match settings.appearance {
        Appearance::System => None,
        Appearance::Light => Some(Theme::Light),
        Appearance::Dark => Some(Theme::Dark),
    });
}

fn apply_dock_visibility(_app: &AppHandle, _settings: &Settings) {
    #[cfg(target_os = "macos")]
    {
        let policy = if _settings.show_in_dock {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = _app.set_activation_policy(policy);
    }
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    controller: State<'_, Controller>,
    settings: Settings,
) -> Result<Snapshot, String> {
    settings.validate()?;
    let (snapshot, appearance_changed, dock_changed) = {
        let mut model = controller.model()?;
        let previous = &model.settings;
        let old_key = parse_hotkey(&previous.hotkey)?;
        let new_key = parse_hotkey(&settings.hotkey)?;
        let shortcuts = app.global_shortcut();
        let reserved = new_key.filter(|&key| Some(key) != old_key);
        if let Some(key) = reserved {
            shortcuts
                .register(key)
                .map_err(|error| format!("无法注册快捷键：{error}"))?;
        }
        let change_login = settings.start_at_login != previous.start_at_login;
        let change_display =
            model.session.is_some() && settings.keep_display_awake != previous.keep_display_awake;
        let mut login_changed = false;
        let mut display_changed = false;
        let result = (|| {
            if change_login {
                set_login(&app, settings.start_at_login)?;
                login_changed = true;
            }
            if change_display {
                platform::set_awake(true, settings.keep_display_awake)?;
                display_changed = true;
            }
            settings::save(&controller.settings_path, &settings)
                .map_err(|error| format!("无法保存设置：{error}"))
        })();
        if let Err(error) = result {
            if let Some(key) = reserved {
                let _ = shortcuts.unregister(key);
            }
            if login_changed {
                let _ = set_login(&app, previous.start_at_login);
            }
            if display_changed {
                let _ = platform::set_awake(true, previous.keep_display_awake);
            }
            return Err(error);
        }
        if let Some(key) = old_key.filter(|&key| Some(key) != new_key) {
            let _ = shortcuts.unregister(key);
        }
        let appearance_changed = settings.appearance != previous.appearance;
        let dock_changed = settings.show_in_dock != previous.show_in_dock;
        model.settings = settings;
        let now = Instant::now();
        model.refresh(now);
        (model.snapshot(now), appearance_changed, dock_changed)
    };
    if appearance_changed {
        apply_appearance(&app, &snapshot.settings);
    }
    if dock_changed {
        apply_dock_visibility(&app, &snapshot.settings);
    }
    if let Some(tray) = app.tray_by_id(TRAY)
        && let Err(error) = tray_icon(snapshot.settings.icon_style)
            .and_then(|icon| tray.set_icon_templated(Some(icon)))
    {
        eprintln!("无法刷新托盘图标：{error}");
    }
    publish(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn register_lid(app: AppHandle, controller: State<'_, Controller>) -> Result<Snapshot, String> {
    platform::register_lid()?;
    let now = Instant::now();
    let snapshot = {
        let mut model = controller.model()?;
        model.refresh(now);
        model.snapshot(now)
    };
    publish(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn open_lid_settings() {
    platform::open_lid_settings();
}

#[tauri::command]
async fn display_off(app: AppHandle, duration_seconds: Option<u64>) -> Result<Snapshot, String> {
    on_main(&app, move |app| {
        if !cfg!(target_os = "macos") {
            return Err("当前平台不支持关闭显示器。".into());
        }
        let controller = app.state::<Controller>();
        let mut model = controller.model()?;
        if model.session.is_none() {
            model.start(duration_seconds, Instant::now())?;
        }
        Ok(())
    })
    .await?;
    tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(800)))
        .await
        .map_err(|error| error.to_string())?;
    on_main(&app, |app| {
        let controller = app.state::<Controller>();
        let snapshot = {
            let mut model = controller.model()?;
            let now = Instant::now();
            model.refresh(now);
            if model.session.is_none() {
                return Err("保活会话已结束。".into());
            }
            platform::display_off()?;
            model.snapshot(now)
        };
        publish(app, &snapshot);
        Ok(snapshot)
    })
    .await
}

async fn on_main<T: Send + 'static>(
    app: &AppHandle,
    action: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let handle = app.clone();
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = sender.send(action(&handle));
    })
    .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || receiver.recv())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|_| "无法完成操作。".to_string())?
}

#[tauri::command]
fn screensaver(controller: State<'_, Controller>) -> Result<Snapshot, String> {
    platform::screensaver()?;
    Ok(controller.model()?.snapshot(Instant::now()))
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn open_main_window(app: AppHandle) -> Result<(), String> {
    show_window(&app, false).map_err(|error| error.to_string())
}

#[tauri::command]
fn hide_tray_panel(_app: AppHandle) {
    #[cfg(target_os = "macos")]
    crate::tray_panel::hide(&_app);
}

fn show_window(app: &AppHandle, toggle: bool) -> tauri::Result<()> {
    let window = app
        .get_webview_window("main")
        .ok_or(tauri::Error::WindowNotFound)?;
    if toggle && window.is_visible()? {
        return window.hide();
    }
    window.show()?;
    window.unminimize()?;
    window.set_focus()?;
    #[cfg(target_os = "macos")]
    crate::tray_panel::hide(app);
    Ok(())
}

fn create_tray(app: &AppHandle, style: IconStyle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "打开续流", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出续流", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    TrayIconBuilder::with_id(TRAY)
        .icon_templated(tray_icon(style)?)
        .tooltip("续流")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "linux"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                let _ = show_window(app, false);
            }
            "quit" => app.exit(0),
            _ => (),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect: _rect,
                ..
            } = event
            {
                #[cfg(target_os = "macos")]
                crate::tray_panel::toggle(tray.app_handle(), _rect);
                #[cfg(not(target_os = "macos"))]
                let _ = show_window(tray.app_handle(), true);
            }
        })
        .build(app)?;
    Ok(())
}

fn toggle_hotkey(app: &AppHandle) {
    let controller = app.state::<Controller>();
    if let Ok(mut model) = controller.model() {
        let now = Instant::now();
        if model.session.is_some() {
            model.stop();
        } else {
            let duration = model.settings.default_duration_seconds;
            if let Err(error) = model.start(duration, now) {
                eprintln!("{error}");
            }
        }
        let snapshot = model.snapshot(now);
        drop(model);
        publish(app, &snapshot);
    }
}

fn schedule_refresh(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let handle = app.clone();
            if app
                .run_on_main_thread(move || {
                    let controller = handle.state::<Controller>();
                    if let Ok(mut model) = controller.model() {
                        let now = Instant::now();
                        model.refresh(now);
                        let snapshot = model.snapshot(now);
                        drop(model);
                        publish(&handle, &snapshot);
                    }
                })
                .is_err()
            {
                break;
            }
        }
    });
}

pub fn run() -> tauri::Result<()> {
    let builder = tauri::Builder::default().plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, _, event| {
                if event.state == ShortcutState::Pressed {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || toggle_hotkey(&handle));
                }
            })
            .build(),
    );
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_autostart::Builder::new().build());

    let app = builder
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let settings_path = config_dir.join("settings.json");
            app.manage(GatewayController::new(
                config_dir.join("gateway.json"),
                Arc::new(SystemCredentialStore),
            ));
            app.manage(gateway_commands::AgentPreview::default());
            let settings = settings::load(&settings_path).map_err(std::io::Error::other)?;
            apply_appearance(app.handle(), &settings);
            apply_dock_visibility(app.handle(), &settings);
            let icon_style = settings.icon_style;
            if let Some(key) = parse_hotkey(&settings.hotkey).map_err(std::io::Error::other)?
                && let Err(error) = app.global_shortcut().register(key)
            {
                eprintln!("无法注册快捷键：{error}");
            }
            app.manage(Controller {
                model: Mutex::new(Model {
                    settings,
                    session: None,
                }),
                settings_path,
            });
            #[cfg(target_os = "macos")]
            crate::tray_panel::create(app.handle())?;
            create_tray(app.handle(), icon_style)?;
            schedule_refresh(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            start_session,
            stop_session,
            save_settings,
            register_lid,
            open_lid_settings,
            display_off,
            screensaver,
            quit_app,
            open_main_window,
            hide_tray_panel,
            gateway_commands::get_gateway_state,
            gateway_commands::get_gateway_activity,
            gateway_commands::start_gateway,
            gateway_commands::stop_gateway,
            gateway_commands::save_gateway_config,
            gateway_commands::save_gateway_provider,
            gateway_commands::delete_gateway_provider,
            gateway_commands::fetch_gateway_models,
            gateway_commands::reveal_gateway_token,
            gateway_commands::rotate_gateway_token,
            gateway_commands::begin_chatgpt_login,
            gateway_commands::cancel_chatgpt_login,
            gateway_commands::select_chatgpt_account,
            gateway_commands::refresh_chatgpt_models,
            gateway_commands::sign_out_chatgpt,
            gateway_commands::open_chatgpt_usage,
            gateway_commands::preview_gateway_agent,
            gateway_commands::apply_gateway_agent,
        ])
        .build(tauri::generate_context!())?;
    app.run(|_app, event| match event {
        RunEvent::Exit => {
            _app.state::<GatewayController>().abort_now();
            platform::shutdown();
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            let _ = show_window(_app, false);
        }
        _ => (),
    });
    Ok(())
}
