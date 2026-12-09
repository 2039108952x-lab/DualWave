//! DualWave Windows Tauri 2 application entrypoint:
//! - Single-instance CLI argument forwarding (`--mode=`, `--power=`, `--role=`, `--preset=`, `--status`)
//! - System Tray with quick Dual-Mode & DSP controls + safe exit restoration
//! - Global hotkeys (`Ctrl+Alt+M` mode toggle, `Ctrl+Alt+E` DSP toggle, `Ctrl+Alt+S` switch channel)
//!
//! Licensed under AGPL-3.0-or-later.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod prefs;
mod state;
#[cfg(all(target_os = "windows", not(target_env = "msvc")))]
mod webview2_shim;

use std::sync::Arc;

use audio_mixer::ArbiterConfig;
use dsp_engine::DspSettings;
use prefs::{AppPreferences, CloseAction};
use protocol::{DeviceRole, DualMode, LatencyTier};
use serde::Serialize;
use state::{AppSnapshot, AppState, TelemetryTick};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, LogicalSize, Manager, Size, State, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Serialize)]
struct ImportResult {
    count: usize,
    snapshot: AppSnapshot,
}

#[derive(Serialize)]
struct VirtualSpeakerInstallResult {
    message: String,
    snapshot: AppSnapshot,
}

#[tauri::command]
fn get_snapshot(st: State<'_, Arc<AppState>>) -> AppSnapshot {
    st.snapshot()
}

#[tauri::command]
fn get_telemetry(st: State<'_, Arc<AppState>>) -> TelemetryTick {
    st.telemetry()
}

#[tauri::command]
fn set_power(st: State<'_, Arc<AppState>>, power: bool) -> AppSnapshot {
    st.set_power(power)
}

#[tauri::command]
fn set_role(st: State<'_, Arc<AppState>>, role: DeviceRole) -> AppSnapshot {
    st.set_role(role)
}

#[tauri::command]
fn set_hub_device(st: State<'_, Arc<AppState>>, device_id: u32) -> AppSnapshot {
    st.set_hub_device(device_id)
}

#[tauri::command]
fn takeover_as_hub(st: State<'_, Arc<AppState>>) -> AppSnapshot {
    st.takeover_as_hub()
}

#[tauri::command]
fn set_mode(st: State<'_, Arc<AppState>>, mode: DualMode) -> AppSnapshot {
    st.set_mode(mode)
}

#[tauri::command]
fn set_arbiter_config(st: State<'_, Arc<AppState>>, config: ArbiterConfig) -> AppSnapshot {
    st.apply_arbiter_config(config)
}

#[tauri::command]
fn set_channel_volume(
    st: State<'_, Arc<AppState>>,
    is_local: bool,
    gain: f32,
    muted: bool,
) -> AppSnapshot {
    st.set_channel_volume(is_local, gain, muted)
}

#[tauri::command]
fn set_member_volume(
    st: State<'_, Arc<AppState>>,
    device_id: u32,
    gain: f32,
    muted: bool,
) -> AppSnapshot {
    st.set_member_volume(device_id, gain, muted)
}

#[tauri::command]
fn set_member_volume_live(
    st: State<'_, Arc<AppState>>,
    device_id: u32,
    gain: f32,
    muted: bool,
) {
    st.set_member_volume_live(device_id, gain, muted);
}

#[tauri::command]
fn force_active_member(st: State<'_, Arc<AppState>>, device_id: u32) -> AppSnapshot {
    st.force_active_member(device_id)
}

#[tauri::command]
fn rename_device(
    st: State<'_, Arc<AppState>>,
    device_id: u32,
    name: String,
) -> Result<AppSnapshot, String> {
    st.rename_device(device_id, &name)
}

#[tauri::command]
fn force_active_device(st: State<'_, Arc<AppState>>, is_local: bool) -> AppSnapshot {
    st.force_active_device(is_local)
}

#[tauri::command]
fn set_dsp_settings(st: State<'_, Arc<AppState>>, settings: DspSettings) -> AppSnapshot {
    st.set_dsp_settings(settings)
}

#[tauri::command]
fn set_dsp_settings_live(st: State<'_, Arc<AppState>>, settings: DspSettings) {
    st.set_dsp_settings_live(settings);
}

#[tauri::command]
fn set_channel_volume_live(
    st: State<'_, Arc<AppState>>,
    is_local: bool,
    gain: f32,
    muted: bool,
) {
    st.set_channel_volume_live(is_local, gain, muted);
}

#[tauri::command]
fn set_arbiter_config_live(st: State<'_, Arc<AppState>>, config: ArbiterConfig) {
    st.apply_arbiter_config_live(config);
}

#[tauri::command]
fn select_preset(st: State<'_, Arc<AppState>>, name: String) -> AppSnapshot {
    st.select_preset(&name)
}

#[tauri::command]
fn save_custom_preset(st: State<'_, Arc<AppState>>, name: String) -> Result<AppSnapshot, String> {
    st.save_custom_preset(&name)
}

#[tauri::command]
fn import_installed_fxsound_presets(
    st: State<'_, Arc<AppState>>,
) -> Result<ImportResult, String> {
    let (count, snapshot) = st.import_installed_fxsound_presets()?;
    Ok(ImportResult { count, snapshot })
}

#[tauri::command]
fn bind_preset_to_current_headphone(
    st: State<'_, Arc<AppState>>,
    preset_name: String,
) -> AppSnapshot {
    st.bind_preset_to_current_headphone(&preset_name)
}

#[tauri::command]
fn set_target_real_device(st: State<'_, Arc<AppState>>, device_id: String) -> AppSnapshot {
    st.set_target_real_device(&device_id)
}

#[tauri::command]
fn set_prefer_virtual(st: State<'_, Arc<AppState>>, prefer: bool) -> AppSnapshot {
    st.set_prefer_virtual(prefer)
}

#[tauri::command]
fn set_preferred_virtual_device(
    st: State<'_, Arc<AppState>>,
    device_id: Option<String>,
) -> AppSnapshot {
    st.set_preferred_virtual_device(device_id)
}

#[tauri::command]
fn rescan_audio_devices(st: State<'_, Arc<AppState>>) -> AppSnapshot {
    st.rescan_audio_devices()
}

#[tauri::command]
async fn install_virtual_speaker(
    st: State<'_, Arc<AppState>>,
) -> Result<VirtualSpeakerInstallResult, String> {
    let state = Arc::clone(st.inner());
    let (message, snapshot) =
        tauri::async_runtime::spawn_blocking(move || state.install_virtual_speaker(false))
            .await
            .map_err(|e| format!("安装线程异常：{e}"))??;
    Ok(VirtualSpeakerInstallResult { message, snapshot })
}

#[tauri::command]
async fn uninstall_virtual_speaker(
    st: State<'_, Arc<AppState>>,
) -> Result<VirtualSpeakerInstallResult, String> {
    let state = Arc::clone(st.inner());
    let (message, snapshot) =
        tauri::async_runtime::spawn_blocking(move || state.uninstall_virtual_speaker())
            .await
            .map_err(|e| format!("卸载线程异常：{e}"))??;
    Ok(VirtualSpeakerInstallResult { message, snapshot })
}

#[tauri::command]
fn set_latency_tier(st: State<'_, Arc<AppState>>, tier: LatencyTier) -> AppSnapshot {
    st.set_latency_tier(tier)
}

#[tauri::command]
fn pair_with_peer(
    st: State<'_, Arc<AppState>>,
    ip: String,
    port: u16,
    pubkey_hex: String,
    pin: String,
) -> Result<AppSnapshot, String> {
    st.pair_with_peer(&ip, port, &pubkey_hex, &pin)
}

#[tauri::command]
fn pair_with_uri(st: State<'_, Arc<AppState>>, uri: String) -> Result<AppSnapshot, String> {
    st.pair_with_uri(&uri)
}

#[tauri::command]
fn connect_usb_tunnel(st: State<'_, Arc<AppState>>, serial: String) -> Result<AppSnapshot, String> {
    st.connect_usb_tunnel(&serial)
}

#[tauri::command]
fn disconnect_peer(st: State<'_, Arc<AppState>>) -> AppSnapshot {
    st.disconnect_peer()
}

#[tauri::command]
fn disconnect_member(st: State<'_, Arc<AppState>>, device_id: u32) -> AppSnapshot {
    st.disconnect_member(device_id)
}

#[tauri::command]
fn disconnect_all(st: State<'_, Arc<AppState>>) -> AppSnapshot {
    st.disconnect_all()
}

#[tauri::command]
fn rotate_pairing_pin(st: State<'_, Arc<AppState>>) -> AppSnapshot {
    st.rotate_pairing_pin()
}

#[tauri::command]
fn set_view_mode(window: tauri::WebviewWindow, lite: bool) -> Result<(), String> {
    let size = if lite {
        LogicalSize::new(620.0, 320.0)
    } else {
        LogicalSize::new(1060.0, 680.0)
    };
    window
        .set_size(Size::Logical(size))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_preferences(
    st: State<'_, Arc<AppState>>,
    preferences: AppPreferences,
) -> Result<AppSnapshot, String> {
    st.update_preferences(preferences)
}

#[tauri::command]
fn confirm_close_action(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    st: State<'_, Arc<AppState>>,
    action: CloseAction,
    remember: bool,
) -> Result<(), String> {
    st.record_close_choice(action, remember)?;
    match action {
        CloseAction::MinimizeToTray => {
            let _ = window.hide();
        }
        CloseAction::ExitApp => {
            st.shutdown();
            app.exit(0);
        }
    }
    Ok(())
}

fn write_driver_status_file(args: &[String], content: &str) {
    if let Some(arg) = args.iter().find(|a| a.starts_with("--driver-status-file=")) {
        let raw_path = arg
            .trim_start_matches("--driver-status-file=")
            .trim_matches('"');
        let _ = std::fs::write(raw_path, content);
    }
}

fn main() {
    let startup_args: Vec<String> = std::env::args().skip(1).collect();

    // Self-elevated driver provisioning helpers (invoked via UAC runas; exit immediately after ~1-2s)
    if startup_args.iter().any(|a| a == "--install-virtual-driver") {
        match win_audio::install_embedded_virtual_speaker_elevated() {
            Ok(msg) => {
                write_driver_status_file(&startup_args, &format!("OK:{msg}"));
                std::process::exit(0);
            }
            Err(e) => {
                write_driver_status_file(&startup_args, &format!("ERR:{e}"));
                std::process::exit(1);
            }
        }
    }
    if startup_args.iter().any(|a| a == "--uninstall-virtual-driver") {
        match win_audio::uninstall_embedded_virtual_speaker_elevated() {
            Ok(msg) => {
                write_driver_status_file(&startup_args, &format!("OK:{msg}"));
                std::process::exit(0);
            }
            Err(e) => {
                write_driver_status_file(&startup_args, &format!("ERR:{e}"));
                std::process::exit(1);
            }
        }
    }

    // Headless `--status` JSON snapshot mode (mirrors FxSound CLI contract)
    if startup_args.iter().any(|a| a == "--status") {
        if let Ok(st) = AppState::initialize() {
            if let Ok(json) = serde_json::to_string_pretty(&st.snapshot()) {
                println!("{json}");
            }
            st.shutdown();
            return;
        }
    }

    let start_minimized_arg = startup_args.iter().any(|a| a == "--minimized");
    let app_state = AppState::initialize().expect("initialize DualWave desktop state");
    app_state.apply_cli_args(&startup_args);

    let state_for_single = Arc::clone(&app_state);
    let state_for_setup = Arc::clone(&app_state);
    let state_for_close = Arc::clone(&app_state);
    let state_for_exit = Arc::clone(&app_state);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, args, _cwd| {
            state_for_single.apply_cli_args(&args);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(app_state)
        .setup(move |app| {
            // System Tray menu
            let item_show = MenuItemBuilder::with_id("show", "显示 DualWave 面板").build(app)?;
            let item_m1 = MenuItemBuilder::with_id("mode_excl", "模式一：谁发声切谁（独占）").build(app)?;
            let item_m2 = MenuItemBuilder::with_id("mode_mix", "模式二：多设备同时发声").build(app)?;
            let item_dsp = MenuItemBuilder::with_id("toggle_dsp", "开关 FxSound 音效").build(app)?;
            let item_quit = MenuItemBuilder::with_id("quit", "退出（恢复默认耳机）").build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .items(&[&item_show, &item_m1, &item_m2, &item_dsp, &item_quit])
                .build()?;

            let st_tray = Arc::clone(&state_for_setup);
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .tooltip("DualWave · 虚拟双模耳机中枢")
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "mode_excl" => {
                        let _ = st_tray.set_mode(DualMode::Exclusive);
                    }
                    "mode_mix" => {
                        let _ = st_tray.set_mode(DualMode::SimultaneousMix);
                    }
                    "toggle_dsp" => {
                        st_tray.toggle_power();
                    }
                    "quit" => {
                        st_tray.shutdown();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            // Global Hotkeys: Ctrl+Alt+M (toggle DualMode), Ctrl+Alt+E (DSP Power), Ctrl+Alt+S (switch active)
            let sc_mode = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyM);
            let sc_dsp = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyE);
            let sc_switch = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyS);

            let st_m = Arc::clone(&state_for_setup);
            let _ = app.global_shortcut().on_shortcut(sc_mode, move |_, _, ev| {
                if ev.state == ShortcutState::Pressed {
                    let _ = st_m.toggle_mode();
                }
            });
            let st_e = Arc::clone(&state_for_setup);
            let _ = app.global_shortcut().on_shortcut(sc_dsp, move |_, _, ev| {
                if ev.state == ShortcutState::Pressed {
                    st_e.toggle_power();
                }
            });
            let st_s = Arc::clone(&state_for_setup);
            let _ = app
                .global_shortcut()
                .on_shortcut(sc_switch, move |_, _, ev| {
                    if ev.state == ShortcutState::Pressed {
                        let _ = st_s.toggle_active_exclusive();
                    }
                });

            if start_minimized_arg {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            } else {
                // Zero-config first-launch auto-provisioning: if no independent virtual speaker
                // exists yet, automatically install our embedded WHQL-signed virtual speaker and lock it!
                let st_auto = Arc::clone(&state_for_setup);
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(650));
                    if st_auto.should_auto_install_virtual_speaker() {
                        let repairing = st_auto.needs_virtual_speaker_label_repair();
                        let prompt = if repairing {
                            "检测到旧版虚拟扬声器名称为空白，正在自动修复为「DualWave 虚拟扬声器」，请在系统弹窗点击「是」…"
                        } else {
                            "首次启动正在自动新增内置 WHQL「DualWave 虚拟扬声器」，请在系统弹窗点击「是」…"
                        };
                        let _ = app_handle.emit("dualwave://driver-notice", prompt);
                        match st_auto.install_virtual_speaker(true) {
                            Ok((msg, _)) => {
                                let _ = app_handle.emit("dualwave://driver-notice", msg);
                            }
                            Err(err) => {
                                let _ = app_handle.emit("dualwave://driver-notice", err);
                            }
                        }
                    }
                });
            }

            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let prefs = state_for_close.preferences();
                if prefs.remember_close_choice {
                    match prefs.close_action {
                        CloseAction::MinimizeToTray => {
                            let _ = window.hide();
                            api.prevent_close();
                        }
                        CloseAction::ExitApp => {
                            state_for_close.shutdown();
                            window.app_handle().exit(0);
                        }
                    }
                } else {
                    api.prevent_close();
                    let _ = window.emit("dualwave://close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_telemetry,
            set_power,
            set_role,
            set_hub_device,
            takeover_as_hub,
            set_mode,
            set_arbiter_config,
            set_arbiter_config_live,
            set_channel_volume,
            set_channel_volume_live,
            set_member_volume,
            set_member_volume_live,
            force_active_device,
            force_active_member,
            rename_device,
            set_dsp_settings,
            set_dsp_settings_live,
            select_preset,
            save_custom_preset,
            import_installed_fxsound_presets,
            bind_preset_to_current_headphone,
            set_target_real_device,
            set_prefer_virtual,
            set_preferred_virtual_device,
            rescan_audio_devices,
            install_virtual_speaker,
            uninstall_virtual_speaker,
            set_latency_tier,
            pair_with_peer,
            pair_with_uri,
            connect_usb_tunnel,
            disconnect_peer,
            disconnect_member,
            disconnect_all,
            rotate_pairing_pin,
            set_view_mode,
            update_preferences,
            confirm_close_action,
        ])
        .build(tauri::generate_context!())
        .expect("build DualWave desktop app")
        .run(move |_app, event| {
            if let tauri::RunEvent::Exit = event {
                state_for_exit.shutdown();
            }
        });
}
