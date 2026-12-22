//! Native Windows 11 desktop application shell (100% safe Rust — zero `unsafe` blocks).
//!
//! Uses WebView2 (`wry` + `tao`, preinstalled on Windows 11), `tray-icon`, `global-hotkey`,
//! `window-vibrancy` (Mica/Acrylic), `arboard`, and `rfd` to ship as a single standalone `.exe`.

use crate::router::{unix_now, DaemonState};
use arboard::Clipboard;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use rfd::FileDialog;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::{Icon as WindowIcon, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{
    Icon as TrayIconImg, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
};
use wi_privacy::ClipboardFlags;
use wi_protocol::{methods, JsonRpcRequest, JsonRpcResponse};
use wi_store::FileStore;
use wry::{WebView, WebViewBuilder};

const UI_HTML_TEMPLATE: &str = include_str!("ui.html");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    Control,
    Chat,
    Pill,
}

#[derive(Debug)]
enum UserEvent {
    IpcFromUi(Surface, String),
    RpcReply(Surface, String),
    BroadcastState,
    SwitchChatTab(String),
    FileSummarized,
    Toast(Surface, String, bool),
    ClipboardCopied(String),
    TrayClick,
    MenuAction(String),
    Hotkey(u32),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum UiEnvelope {
    Rpc {
        req: JsonRpcRequest,
    },
    Host {
        cmd: String,
        #[serde(default)]
        tab: Option<String>,
        #[serde(default)]
        text: Option<String>,
    },
}

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("WindowsIntelligence")
}

fn build_html(mode: &str) -> String {
    let inject = format!("<script>window.__WI_MODE = \"{mode}\";</script>");
    UI_HTML_TEMPLATE.replace("</head>", &format!("{inject}</head>"))
}

/// Generate a crisp 32x32 monochrome geometric ring + dot RGBA icon in memory (zero `.ico` needed).
fn generate_icon_rgba() -> Vec<u8> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let c = 15.5f32;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - c;
            let dy = y as f32 - c;
            let r = (dx * dx + dy * dy).sqrt();
            let ring_alpha = if (9.2..=12.4).contains(&r) {
                1.0f32
            } else if (8.2..9.2).contains(&r) {
                r - 8.2
            } else if (12.4..13.4).contains(&r) {
                13.4 - r
            } else {
                0.0
            };
            let dot_alpha = if r <= 3.6 {
                1.0f32
            } else if r <= 4.6 {
                4.6 - r
            } else {
                0.0
            };
            let a = (ring_alpha.max(dot_alpha).clamp(0.0, 1.0) * 255.0) as u8;
            let idx = (y * size + x) * 4;
            if dot_alpha > 0.2 {
                // Soft mint center dot matching Local-First aesthetic
                rgba[idx] = 108;
                rgba[idx + 1] = 203;
                rgba[idx + 2] = 151;
                rgba[idx + 3] = a;
            } else {
                rgba[idx] = 240;
                rgba[idx + 1] = 244;
                rgba[idx + 2] = 248;
                rgba[idx + 3] = a;
            }
        }
    }
    rgba
}

fn eval_json(wv: &WebView, payload: &serde_json::Value) {
    if let Ok(json) = serde_json::to_string(payload) {
        let script = format!("window.__WI_RECEIVE && window.__WI_RECEIVE({json});");
        let _ = wv.evaluate_script(&script);
    }
}

fn position_control_window(win: &Window) {
    if let Some(mon) = win.current_monitor().or_else(|| win.primary_monitor()) {
        let scale = mon.scale_factor();
        let m_size = mon.size().to_logical::<f64>(scale);
        let m_pos = mon.position().to_logical::<f64>(scale);
        let w = 380.0;
        let h = 540.0;
        let x = m_pos.x + (m_size.width - w - 16.0).max(0.0);
        let y = m_pos.y + (m_size.height - h - 62.0).max(0.0);
        win.set_outer_position(LogicalPosition::new(x, y));
    }
}

fn position_pill_window(win: &Window) {
    if let Some(mon) = win.current_monitor().or_else(|| win.primary_monitor()) {
        let scale = mon.scale_factor();
        let m_size = mon.size().to_logical::<f64>(scale);
        let m_pos = mon.position().to_logical::<f64>(scale);
        let w = 480.0;
        let x = m_pos.x + ((m_size.width - w) * 0.5).max(0.0);
        let y = m_pos.y + (m_size.height * 0.22).max(40.0);
        win.set_outer_position(LogicalPosition::new(x, y));
    }
}

fn show_surface(win: &Window, wv: &WebView, surface: Surface) {
    if surface == Surface::Control {
        position_control_window(win);
    } else if surface == Surface::Pill {
        position_pill_window(win);
    }
    win.set_visible(true);
    let _ = win.set_focus();
    let _ = wv.focus();
}

pub fn run(start_hidden: bool, initial_file: Option<String>) {
    let dir = data_dir();
    let store = FileStore::open(dir.join("vault.json")).unwrap_or_else(|_| {
        FileStore::open(std::env::temp_dir().join("wi-fallback-vault.json"))
            .expect("fallback store")
    });
    let state = Arc::new(Mutex::new(DaemonState::new(store).with_data_dir(dir)));
    let running = Arc::new(AtomicBool::new(true));
    let self_copy_hash: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy: EventLoopProxy<UserEvent> = event_loop.create_proxy();

    // Register global hotkeys (conflict-checked, reported cleanly in Control Center).
    let hk_manager = GlobalHotKeyManager::new().ok();
    let hk_pill = HotKey::new(Some(Modifiers::META | Modifiers::ALT), Code::Space);
    let hk_control = HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyI);
    let hk_chat = HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyC);
    let hk_pause = HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyP);
    let mut conflicts = Vec::new();
    if let Some(mgr) = &hk_manager {
        for (label, hk) in [
            ("Win+Alt+Space", hk_pill),
            ("Win+Shift+I", hk_control),
            ("Win+Shift+C", hk_chat),
            ("Win+Shift+P", hk_pause),
        ] {
            if mgr.register(hk).is_err() {
                conflicts.push(label.to_owned());
            }
        }
    }
    if let Ok(mut guard) = state.lock() {
        guard.hotkey_conflicts = conflicts;
    }

    // Icon for windows and system tray.
    let rgba = generate_icon_rgba();
    let tray_icon_img = TrayIconImg::from_rgba(rgba.clone(), 32, 32).expect("tray icon");
    let win_icon = WindowIcon::from_rgba(rgba, 32, 32).ok();

    // System tray menu.
    let menu = Menu::new();
    let m_control = MenuItem::with_id("control", "Control Center  (Win+Shift+I)", true, None);
    let m_chat = MenuItem::with_id("chat", "Chat Center  (Win+Shift+C)", true, None);
    let m_pill = MenuItem::with_id("pill", "Quick Pill  (Win+Alt+Space)", true, None);
    let m_pause = MenuItem::with_id("pause", "Pause / Resume  (Win+Shift+P)", true, None);
    let m_settings = MenuItem::with_id("settings", "Settings", true, None);
    let m_quit = MenuItem::with_id("quit", "Quit", true, None);
    let _ = menu.append(&m_control);
    let _ = menu.append(&m_chat);
    let _ = menu.append(&m_pill);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&m_pause);
    let _ = menu.append(&m_settings);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&m_quit);

    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Windows Intelligence")
        .with_icon(tray_icon_img)
        .build()
        .ok();

    // Build 3 native Fluent 2 windows.
    let control_win = WindowBuilder::new()
        .with_title("Windows Intelligence")
        .with_inner_size(LogicalSize::new(380.0, 540.0))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(true)
        .with_visible(!start_hidden && initial_file.is_none())
        .with_window_icon(win_icon.clone())
        .build(&event_loop)
        .expect("control window");
    let _ = window_vibrancy::apply_acrylic(&control_win, Some((24, 24, 27, 220)));
    position_control_window(&control_win);

    let chat_win = WindowBuilder::new()
        .with_title("Windows Intelligence — Chat Center")
        .with_inner_size(LogicalSize::new(560.0, 720.0))
        .with_min_inner_size(LogicalSize::new(420.0, 520.0))
        .with_resizable(true)
        .with_visible(initial_file.is_some())
        .with_window_icon(win_icon.clone())
        .build(&event_loop)
        .expect("chat window");
    let _ = window_vibrancy::apply_mica(&chat_win, Some(true));

    let pill_win = WindowBuilder::new()
        .with_title("Windows Intelligence — Quick Pill")
        .with_inner_size(LogicalSize::new(480.0, 230.0))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(true)
        .with_visible(false)
        .with_window_icon(win_icon)
        .build(&event_loop)
        .expect("pill window");
    let _ = window_vibrancy::apply_acrylic(&pill_win, Some((24, 24, 27, 230)));
    position_pill_window(&pill_win);

    let make_wv = |win: &Window, mode: &str, surface: Surface, p: EventLoopProxy<UserEvent>| {
        WebViewBuilder::new()
            .with_transparent(true)
            .with_html(build_html(mode))
            .with_ipc_handler(move |req| {
                let _ = p.send_event(UserEvent::IpcFromUi(surface, req.into_body()));
            })
            .build(win)
            .expect("webview")
    };

    let control_wv = make_wv(&control_win, "control", Surface::Control, proxy.clone());
    let chat_wv = make_wv(&chat_win, "chat", Surface::Chat, proxy.clone());
    let pill_wv = make_wv(&pill_win, "pill", Surface::Pill, proxy.clone());

    // Event forwarders for tray icons, menus, and global hotkeys.
    let tray_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tray_proxy.send_event(UserEvent::TrayClick);
        }
    }));

    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = menu_proxy.send_event(UserEvent::MenuAction(event.id.0));
    })));

    let hk_proxy = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            let _ = hk_proxy.send_event(UserEvent::Hotkey(event.id));
        }
    }));

    // Silent clipboard watcher thread (drops secrets immediately via wi-privacy).
    let clip_running = running.clone();
    let clip_proxy = proxy.clone();
    let clip_self = self_copy_hash.clone();
    thread::spawn(move || {
        let mut last_seen = String::new();
        let mut cb = Clipboard::new().ok();
        while clip_running.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(750));
            if cb.is_none() {
                cb = Clipboard::new().ok();
                continue;
            }
            if let Some(ref mut board) = cb {
                if let Ok(text) = board.get_text() {
                    let trimmed = text.trim();
                    if trimmed.is_empty() || trimmed.len() > 32_000 {
                        continue;
                    }
                    let hash = blake3::hash(trimmed.as_bytes()).to_hex().to_string();
                    if hash == last_seen {
                        continue;
                    }
                    last_seen = hash.clone();
                    if clip_self.lock().ok().and_then(|g| g.clone()).as_deref()
                        == Some(hash.as_str())
                    {
                        continue;
                    }
                    let _ = clip_proxy.send_event(UserEvent::ClipboardCopied(text));
                }
            }
        }
    });

    // Optional `--summarize <file>` startup argument.
    if let Some(path) = initial_file {
        let st = state.clone();
        let p = proxy.clone();
        thread::spawn(move || {
            let res = st
                .lock()
                .ok()
                .and_then(|mut d| d.summarize_file_path(&path).ok());
            if res.is_some() {
                let _ = p.send_event(UserEvent::FileSummarized);
            }
        });
    }

    let hk_pill_id = hk_pill.id();
    let hk_control_id = hk_control.id();
    let hk_chat_id = hk_chat.id();
    let hk_pause_id = hk_pause.id();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Keep daemon alive quietly in system tray on window close.
                if window_id == control_win.id() {
                    control_win.set_visible(false);
                } else if window_id == chat_win.id() {
                    chat_win.set_visible(false);
                } else if window_id == pill_win.id() {
                    pill_win.set_visible(false);
                }
            }
            Event::UserEvent(UserEvent::TrayClick) => {
                let vis = control_win.is_visible();
                if vis {
                    control_win.set_visible(false);
                } else {
                    show_surface(&control_win, &control_wv, Surface::Control);
                }
            }
            Event::UserEvent(UserEvent::MenuAction(id)) => match id.as_str() {
                "control" => show_surface(&control_win, &control_wv, Surface::Control),
                "chat" => {
                    let _ = proxy.send_event(UserEvent::SwitchChatTab("chat".to_owned()));
                    show_surface(&chat_win, &chat_wv, Surface::Chat);
                }
                "settings" => {
                    let _ = proxy.send_event(UserEvent::SwitchChatTab("settings".to_owned()));
                    show_surface(&chat_win, &chat_wv, Surface::Chat);
                }
                "pill" => show_surface(&pill_win, &pill_wv, Surface::Pill),
                "pause" => {
                    if let Ok(mut d) = state.lock() {
                        d.paused = !d.paused;
                        if d.paused {
                            d.last_clipboard = None;
                            d.last_clipboard_full = None;
                            d.last_clipboard_hash = None;
                        }
                    }
                    let _ = proxy.send_event(UserEvent::BroadcastState);
                }
                "quit" => {
                    running.store(false, Ordering::Relaxed);
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Hotkey(id)) => {
                if id == hk_pill_id {
                    if pill_win.is_visible() {
                        pill_win.set_visible(false);
                    } else {
                        show_surface(&pill_win, &pill_wv, Surface::Pill);
                    }
                } else if id == hk_control_id {
                    if control_win.is_visible() {
                        control_win.set_visible(false);
                    } else {
                        show_surface(&control_win, &control_wv, Surface::Control);
                    }
                } else if id == hk_chat_id {
                    if chat_win.is_visible() {
                        chat_win.set_visible(false);
                    } else {
                        show_surface(&chat_win, &chat_wv, Surface::Chat);
                    }
                } else if id == hk_pause_id {
                    if let Ok(mut d) = state.lock() {
                        d.paused = !d.paused;
                        if d.paused {
                            d.last_clipboard = None;
                            d.last_clipboard_full = None;
                        }
                    }
                    let _ = proxy.send_event(UserEvent::BroadcastState);
                }
            }
            Event::UserEvent(UserEvent::ClipboardCopied(text)) => {
                if let Ok(mut d) = state.lock() {
                    let _ = d.ingest_clipboard(
                        "desktop",
                        ClipboardFlags::ordinary_copy(),
                        &text,
                        unix_now(),
                    );
                }
                let _ = proxy.send_event(UserEvent::BroadcastState);
            }
            Event::UserEvent(UserEvent::BroadcastState) => {
                if let Ok(d) = state.lock() {
                    let payload = serde_json::json!({
                        "kind": "event",
                        "name": "state_changed",
                        "data": d.control_center_state()
                    });
                    eval_json(&control_wv, &payload);
                    eval_json(&chat_wv, &payload);
                }
            }
            Event::UserEvent(UserEvent::SwitchChatTab(tab)) => {
                let payload = serde_json::json!({
                    "kind": "event",
                    "name": "switch_tab",
                    "data": tab
                });
                eval_json(&chat_wv, &payload);
            }
            Event::UserEvent(UserEvent::FileSummarized) => {
                show_surface(&chat_win, &chat_wv, Surface::Chat);
                eval_json(
                    &chat_wv,
                    &serde_json::json!({ "kind": "event", "name": "file_summarized" }),
                );
            }
            Event::UserEvent(UserEvent::Toast(surface, text, warn)) => {
                let target = match surface {
                    Surface::Control => &control_wv,
                    Surface::Chat => &chat_wv,
                    Surface::Pill => &pill_wv,
                };
                eval_json(
                    target,
                    &serde_json::json!({
                        "kind": "event",
                        "name": "toast",
                        "data": { "text": text, "warn": warn }
                    }),
                );
            }
            Event::UserEvent(UserEvent::RpcReply(surface, raw_resp)) => {
                if let Ok(resp) = serde_json::from_str::<JsonRpcResponse>(&raw_resp) {
                    let target = match surface {
                        Surface::Control => &control_wv,
                        Surface::Chat => &chat_wv,
                        Surface::Pill => &pill_wv,
                    };
                    eval_json(
                        target,
                        &serde_json::json!({ "kind": "rpc_response", "resp": resp }),
                    );
                }
            }
            Event::UserEvent(UserEvent::IpcFromUi(surface, body)) => {
                let Ok(env) = serde_json::from_str::<UiEnvelope>(&body) else {
                    return;
                };
                match env {
                    UiEnvelope::Host { cmd, tab, text } => match cmd.as_str() {
                        "hide_window" => match surface {
                            Surface::Control => control_win.set_visible(false),
                            Surface::Chat => chat_win.set_visible(false),
                            Surface::Pill => pill_win.set_visible(false),
                        },
                        "drag_window" => {
                            let win = match surface {
                                Surface::Control => &control_win,
                                Surface::Chat => &chat_win,
                                Surface::Pill => &pill_win,
                            };
                            let _ = win.drag_window();
                        }
                        "open_chat" => {
                            if let Some(t) = tab {
                                let _ = proxy.send_event(UserEvent::SwitchChatTab(t));
                            }
                            show_surface(&chat_win, &chat_wv, Surface::Chat);
                        }
                        "open_pill" => show_surface(&pill_win, &pill_wv, Surface::Pill),
                        "set_clipboard" => {
                            if let Some(t) = text {
                                let hash = blake3::hash(t.trim().as_bytes()).to_hex().to_string();
                                if let Ok(mut g) = self_copy_hash.lock() {
                                    *g = Some(hash);
                                }
                                if let Ok(mut cb) = Clipboard::new() {
                                    let _ = cb.set_text(t);
                                }
                            }
                        }
                        "pick_file_summarize" => {
                            let st = state.clone();
                            let p = proxy.clone();
                            thread::spawn(move || {
                                if let Some(path) = FileDialog::new().pick_file() {
                                    let path_str = path.display().to_string();
                                    let result = {
                                        st.lock().ok().map(|mut d| d.summarize_file_path(&path_str))
                                    };
                                    match result {
                                        Some(Ok(_)) => {
                                            let _ = p.send_event(UserEvent::FileSummarized);
                                        }
                                        Some(Err(e)) => {
                                            let _ =
                                                p.send_event(UserEvent::Toast(surface, e, true));
                                        }
                                        None => {}
                                    }
                                }
                            });
                        }
                        _ => {}
                    },
                    UiEnvelope::Rpc { req } => {
                        let is_slow = matches!(
                            req.method.as_str(),
                            methods::PROBE_LOCAL_AI
                                | methods::CHAT_SEND
                                | methods::ASK_QUICK
                                | methods::FILE_SUMMARIZE
                                | methods::CLIPBOARD_ACTION
                        );
                        let should_broadcast = matches!(
                            req.method.as_str(),
                            methods::SET_TOGGLE
                                | methods::SET_PAUSED
                                | methods::SET_APP_RULE
                                | methods::UPDATE_SETTINGS
                                | methods::DELETE_ALL_DATA
                                | methods::PROBE_LOCAL_AI
                        );
                        if is_slow {
                            let st = state.clone();
                            let p = proxy.clone();
                            thread::spawn(move || {
                                let resp = st.lock().map(|mut d| d.handle_request(req));
                                if let Ok(r) = resp {
                                    if let Ok(raw) = serde_json::to_string(&r) {
                                        let _ = p.send_event(UserEvent::RpcReply(surface, raw));
                                    }
                                }
                                if should_broadcast {
                                    let _ = p.send_event(UserEvent::BroadcastState);
                                }
                            });
                        } else if let Ok(mut d) = state.lock() {
                            let resp = d.handle_request(req);
                            if let Ok(raw) = serde_json::to_string(&resp) {
                                let _ = proxy.send_event(UserEvent::RpcReply(surface, raw));
                            }
                            if should_broadcast {
                                let _ = proxy.send_event(UserEvent::BroadcastState);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    });
}
