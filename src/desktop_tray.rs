//! Windows System Tray (`tray-icon`) and Global Hotkeys (`global-hotkey`) integration.
//!
//! On Windows desktop targets, both the system tray icon/menu and global hotkey manager run on a
//! dedicated background thread with a Win32 message pump so events continue arriving even while
//! the main window is hidden in the tray, without exposing `!Send` Win32 handles to Tokio/Dioxus.
//! On Android and other non-Windows targets, clean no-op stubs are provided while hotkey parsing
//! and validation remain available cross-platform.

/// Actions emitted by the Windows system tray icon and its context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    TogglePlay,
    NextTrack,
    PrevTrack,
    QuitApp,
}

/// Actions emitted when a registered global hotkey is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    PlayPause,
    Next,
    Prev,
    Like,
    VolUp,
    VolDown,
}

/// User-configurable global hotkey bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyBindings {
    pub enabled: bool,
    pub play_pause: String,
    pub next: String,
    pub prev: String,
    pub like: String,
    pub vol_up: String,
    pub vol_down: String,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            enabled: true,
            play_pause: "Ctrl+Alt+P".to_string(),
            next: "Ctrl+Alt+Right".to_string(),
            prev: "Ctrl+Alt+Left".to_string(),
            like: "Ctrl+Alt+L".to_string(),
            vol_up: "Ctrl+Alt+Up".to_string(),
            vol_down: "Ctrl+Alt+Down".to_string(),
        }
    }
}

/// Initializes the system tray icon and global hotkeys thread (idempotent) and applies
/// `initial_bindings`.
pub fn init_tray_and_hotkeys(initial_bindings: HotkeyBindings) {
    imp::init_tray_and_hotkeys(initial_bindings);
}

/// Updates the active global hotkey registrations to match `bindings`.
pub fn update_hotkeys(bindings: HotkeyBindings) {
    imp::update_hotkeys(bindings);
}

/// Drains all queued tray icon / tray menu actions without blocking.
pub fn poll_tray_actions() -> Vec<TrayAction> {
    imp::poll_tray_actions()
}

/// Drains all queued global hotkey actions without blocking.
pub fn poll_hotkey_actions() -> Vec<HotkeyAction> {
    imp::poll_hotkey_actions()
}

/// Validates and normalizes a hotkey string (e.g. `"ctrl + alt + p"` -> `"Ctrl+Alt+P"`).
///
/// Supports modifiers `Ctrl`/`Control`, `Alt`, `Shift`, `Win`/`Super`/`Meta`, and keys
/// `A..Z`, `0..9`, `F1..F12`, `Space`, `Left`/`Right`/`Up`/`Down`, `Plus`/`Equal`, `Minus`,
/// `MediaPlayPause`, `MediaTrackNext`, `MediaTrackPrevious`.
pub fn validate_hotkey_str(spec: &str) -> Result<String, String> {
    parse_hotkey_spec(spec).map(|parsed| parsed.canonical_string())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ParsedModifiers {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

impl ParsedModifiers {
    fn is_empty(self) -> bool {
        !self.ctrl && !self.alt && !self.shift && !self.win
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParsedKey {
    Letter(u8),
    Digit(u8),
    Function(u8),
    Space,
    Left,
    Right,
    Up,
    Down,
    Plus,
    Equal,
    Minus,
    MediaPlayPause,
    MediaTrackNext,
    MediaTrackPrevious,
}

impl ParsedKey {
    fn allows_no_modifiers(self) -> bool {
        matches!(
            self,
            ParsedKey::Function(_)
                | ParsedKey::MediaPlayPause
                | ParsedKey::MediaTrackNext
                | ParsedKey::MediaTrackPrevious
        )
    }

    fn canonical_name(self) -> String {
        match self {
            ParsedKey::Letter(b) => (b as char).to_string(),
            ParsedKey::Digit(b) => (b as char).to_string(),
            ParsedKey::Function(n) => format!("F{n}"),
            ParsedKey::Space => "Space".to_string(),
            ParsedKey::Left => "Left".to_string(),
            ParsedKey::Right => "Right".to_string(),
            ParsedKey::Up => "Up".to_string(),
            ParsedKey::Down => "Down".to_string(),
            ParsedKey::Plus => "Plus".to_string(),
            ParsedKey::Equal => "Equal".to_string(),
            ParsedKey::Minus => "Minus".to_string(),
            ParsedKey::MediaPlayPause => "MediaPlayPause".to_string(),
            ParsedKey::MediaTrackNext => "MediaTrackNext".to_string(),
            ParsedKey::MediaTrackPrevious => "MediaTrackPrevious".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedHotkey {
    mods: ParsedModifiers,
    key: ParsedKey,
}

impl ParsedHotkey {
    fn canonical_string(self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if self.mods.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.mods.alt {
            parts.push("Alt".to_string());
        }
        if self.mods.shift {
            parts.push("Shift".to_string());
        }
        if self.mods.win {
            parts.push("Win".to_string());
        }
        parts.push(self.key.canonical_name());
        parts.join("+")
    }
}

fn parse_key_token(token: &str) -> Option<ParsedKey> {
    let upper = token.to_ascii_uppercase();
    let bytes = upper.as_bytes();

    if bytes.len() == 1 {
        let b = bytes[0];
        if b.is_ascii_uppercase() {
            return Some(ParsedKey::Letter(b));
        }
        if b.is_ascii_digit() {
            return Some(ParsedKey::Digit(b));
        }
        return match b {
            b'=' => Some(ParsedKey::Equal),
            b'-' => Some(ParsedKey::Minus),
            _ => None,
        };
    }

    if let Some(rest) = upper.strip_prefix("KEY") {
        if rest.len() == 1 && rest.as_bytes()[0].is_ascii_uppercase() {
            return Some(ParsedKey::Letter(rest.as_bytes()[0]));
        }
    }

    if let Some(rest) = upper.strip_prefix("DIGIT") {
        if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
            return Some(ParsedKey::Digit(rest.as_bytes()[0]));
        }
    }

    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u8>() {
            if (1..=12).contains(&n) {
                return Some(ParsedKey::Function(n));
            }
        }
    }

    match upper.as_str() {
        "SPACE" => Some(ParsedKey::Space),
        "LEFT" | "ARROWLEFT" => Some(ParsedKey::Left),
        "RIGHT" | "ARROWRIGHT" => Some(ParsedKey::Right),
        "UP" | "ARROWUP" => Some(ParsedKey::Up),
        "DOWN" | "ARROWDOWN" => Some(ParsedKey::Down),
        "PLUS" => Some(ParsedKey::Plus),
        "EQUAL" | "EQUALS" => Some(ParsedKey::Equal),
        "MINUS" => Some(ParsedKey::Minus),
        "MEDIAPLAYPAUSE" => Some(ParsedKey::MediaPlayPause),
        "MEDIATRACKNEXT" | "MEDIANEXT" => Some(ParsedKey::MediaTrackNext),
        "MEDIATRACKPREVIOUS" | "MEDIATRACKPREV" | "MEDIAPREV" => {
            Some(ParsedKey::MediaTrackPrevious)
        }
        _ => None,
    }
}

fn parse_hotkey_spec(spec: &str) -> Result<ParsedHotkey, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("Комбинация клавиш не может быть пустой".to_string());
    }

    let mut mods = ParsedModifiers::default();
    let mut main_key: Option<ParsedKey> = None;

    for raw in trimmed.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return Err(format!("Некорректный формат комбинации: \"{spec}\""));
        }

        if main_key.is_some() {
            return Err(format!(
                "Модификаторы должны идти перед основной клавишей, и основная клавиша может быть только одна: \"{spec}\""
            ));
        }

        match token.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => mods.ctrl = true,
            "ALT" | "OPTION" => mods.alt = true,
            "SHIFT" => mods.shift = true,
            "WIN" | "SUPER" | "META" | "CMD" | "COMMAND" => mods.win = true,
            _ => match parse_key_token(token) {
                Some(k) => main_key = Some(k),
                None => {
                    return Err(format!("Неподдерживаемая клавиша: \"{token}\""));
                }
            },
        }
    }

    let key = main_key.ok_or_else(|| {
        format!("В комбинации \"{spec}\" отсутствует основная клавиша")
    })?;

    if mods.is_empty() && !key.allows_no_modifiers() {
        return Err(format!(
            "Клавиша \"{}\" требует хотя бы один модификатор (Ctrl, Alt, Shift или Win)",
            key.canonical_name()
        ));
    }

    Ok(ParsedHotkey { mods, key })
}

/// Generates a crisp 32x32 anti-aliased RGBA SpotiRust emblem:
/// a dark slate rounded circle (`#0F172A`) with a 5-bar emerald-cyan equalizer.
#[cfg(any(all(not(target_os = "android"), target_os = "windows"), test))]
fn generate_tray_icon_rgba() -> (Vec<u8>, u32, u32) {
    const SIZE: u32 = 32;
    const SUBSAMPLES: u32 = 4;
    const CENTER: f32 = 16.0;
    const CIRCLE_RADIUS: f32 = 14.8;
    const RING_INNER: f32 = 13.6;

    // Five vertical pill equalizer bars: (center_x, half_height)
    const BARS: [(f32, f32); 5] = [
        (8.0, 3.2),
        (12.0, 6.8),
        (16.0, 9.2),
        (20.0, 5.8),
        (24.0, 2.8),
    ];
    const BAR_HALF_W: f32 = 1.15;

    const BG_RGB: [f32; 3] = [15.0, 23.0, 42.0]; // #0F172A
    const RING_RGB: [f32; 3] = [16.0, 185.0, 129.0]; // #10B981
    const CYAN_RGB: [f32; 3] = [34.0, 211.0, 238.0]; // #22D3EE
    const EMERALD_RGB: [f32; 3] = [52.0, 211.0, 153.0]; // #34D399

    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let inv_sub = 1.0 / (SUBSAMPLES as f32);
    let total_samples = (SUBSAMPLES * SUBSAMPLES) as f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;

            for sy in 0..SUBSAMPLES {
                let py = y as f32 + (sy as f32 + 0.5) * inv_sub;
                for sx in 0..SUBSAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) * inv_sub;

                    let dx_c = px - CENTER;
                    let dy_c = py - CENTER;
                    let dist_c_sq = dx_c * dx_c + dy_c * dy_c;
                    if dist_c_sq > CIRCLE_RADIUS * CIRCLE_RADIUS {
                        continue;
                    }

                    let mut in_bar = false;
                    for &(bx, bh) in &BARS {
                        let dx = (px - bx).abs();
                        let dy = (py - CENTER).abs();
                        if dx <= BAR_HALF_W && dy <= bh {
                            // Rounded top/bottom pill caps
                            let cap_y = (bh - BAR_HALF_W).max(0.0);
                            if dy <= cap_y {
                                in_bar = true;
                                break;
                            } else {
                                let cd = dy - cap_y;
                                if dx * dx + cd * cd <= BAR_HALF_W * BAR_HALF_W {
                                    in_bar = true;
                                    break;
                                }
                            }
                        }
                    }

                    let rgb = if in_bar {
                        let t = (px / SIZE as f32).clamp(0.0, 1.0);
                        [
                            CYAN_RGB[0] + (EMERALD_RGB[0] - CYAN_RGB[0]) * t,
                            CYAN_RGB[1] + (EMERALD_RGB[1] - CYAN_RGB[1]) * t,
                            CYAN_RGB[2] + (EMERALD_RGB[2] - CYAN_RGB[2]) * t,
                        ]
                    } else if dist_c_sq >= RING_INNER * RING_INNER {
                        RING_RGB
                    } else {
                        BG_RGB
                    };
                    acc_r += rgb[0];
                    acc_g += rgb[1];
                    acc_b += rgb[2];
                    acc_a += 1.0;
                }
            }

            if acc_a > 0.0 {
                let r = (acc_r / acc_a).round().clamp(0.0, 255.0) as u8;
                let g = (acc_g / acc_a).round().clamp(0.0, 255.0) as u8;
                let b = (acc_b / acc_a).round().clamp(0.0, 255.0) as u8;
                let a = ((acc_a / total_samples) * 255.0).round().clamp(0.0, 255.0) as u8;
                rgba.extend_from_slice(&[r, g, b, a]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    (rgba, SIZE, SIZE)
}

#[cfg(all(not(target_os = "android"), target_os = "windows"))]
mod imp {
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };

    use super::{
        generate_tray_icon_rgba, parse_hotkey_spec, HotkeyAction, HotkeyBindings, ParsedHotkey,
        ParsedKey, TrayAction,
    };

    const MAX_QUEUED_ACTIONS: usize = 64;
    const PUMP_INTERVAL_MS: u64 = 25;

    static STARTED: OnceLock<()> = OnceLock::new();
    static PENDING_BINDINGS: OnceLock<Mutex<Option<HotkeyBindings>>> = OnceLock::new();
    static TRAY_ACTIONS: OnceLock<Mutex<VecDeque<TrayAction>>> = OnceLock::new();
    static HOTKEY_ACTIONS: OnceLock<Mutex<VecDeque<HotkeyAction>>> = OnceLock::new();

    fn pending_bindings_slot() -> &'static Mutex<Option<HotkeyBindings>> {
        PENDING_BINDINGS.get_or_init(|| Mutex::new(None))
    }

    fn tray_action_queue() -> &'static Mutex<VecDeque<TrayAction>> {
        TRAY_ACTIONS.get_or_init(|| Mutex::new(VecDeque::new()))
    }

    fn hotkey_action_queue() -> &'static Mutex<VecDeque<HotkeyAction>> {
        HOTKEY_ACTIONS.get_or_init(|| Mutex::new(VecDeque::new()))
    }

    fn store_pending_bindings(bindings: HotkeyBindings) {
        let mut slot = match pending_bindings_slot().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        *slot = Some(bindings);
    }

    fn take_pending_bindings() -> Option<HotkeyBindings> {
        let mut slot = match pending_bindings_slot().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        slot.take()
    }

    fn push_tray_action(action: TrayAction) {
        let mut q = match tray_action_queue().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        // Avoid queueing duplicate back-to-back ShowWindow actions (e.g. click + double-click).
        if action == TrayAction::ShowWindow && q.back() == Some(&TrayAction::ShowWindow) {
            return;
        }
        if q.len() >= MAX_QUEUED_ACTIONS {
            q.pop_front();
        }
        q.push_back(action);
    }

    fn push_hotkey_action(action: HotkeyAction) {
        let mut q = match hotkey_action_queue().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if q.len() >= MAX_QUEUED_ACTIONS {
            q.pop_front();
        }
        q.push_back(action);
    }

    pub fn init_tray_and_hotkeys(initial_bindings: HotkeyBindings) {
        store_pending_bindings(initial_bindings);
        STARTED.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("spotirust-tray-hotkeys".to_string())
                .spawn(tray_and_hotkeys_thread_main);
        });
    }

    pub fn update_hotkeys(bindings: HotkeyBindings) {
        store_pending_bindings(bindings);
    }

    pub fn poll_tray_actions() -> Vec<TrayAction> {
        match tray_action_queue().lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(poisoned) => poisoned.into_inner().drain(..).collect(),
        }
    }

    pub fn poll_hotkey_actions() -> Vec<HotkeyAction> {
        match hotkey_action_queue().lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(poisoned) => poisoned.into_inner().drain(..).collect(),
        }
    }

    fn parsed_to_global_hotkey(parsed: ParsedHotkey) -> HotKey {
        let mut mods = Modifiers::empty();
        if parsed.mods.ctrl {
            mods |= Modifiers::CONTROL;
        }
        if parsed.mods.alt {
            mods |= Modifiers::ALT;
        }
        if parsed.mods.shift {
            mods |= Modifiers::SHIFT;
        }
        if parsed.mods.win {
            mods |= Modifiers::SUPER;
        }

        let code = match parsed.key {
            ParsedKey::Letter(b'A') => Code::KeyA,
            ParsedKey::Letter(b'B') => Code::KeyB,
            ParsedKey::Letter(b'C') => Code::KeyC,
            ParsedKey::Letter(b'D') => Code::KeyD,
            ParsedKey::Letter(b'E') => Code::KeyE,
            ParsedKey::Letter(b'F') => Code::KeyF,
            ParsedKey::Letter(b'G') => Code::KeyG,
            ParsedKey::Letter(b'H') => Code::KeyH,
            ParsedKey::Letter(b'I') => Code::KeyI,
            ParsedKey::Letter(b'J') => Code::KeyJ,
            ParsedKey::Letter(b'K') => Code::KeyK,
            ParsedKey::Letter(b'L') => Code::KeyL,
            ParsedKey::Letter(b'M') => Code::KeyM,
            ParsedKey::Letter(b'N') => Code::KeyN,
            ParsedKey::Letter(b'O') => Code::KeyO,
            ParsedKey::Letter(b'P') => Code::KeyP,
            ParsedKey::Letter(b'Q') => Code::KeyQ,
            ParsedKey::Letter(b'R') => Code::KeyR,
            ParsedKey::Letter(b'S') => Code::KeyS,
            ParsedKey::Letter(b'T') => Code::KeyT,
            ParsedKey::Letter(b'U') => Code::KeyU,
            ParsedKey::Letter(b'V') => Code::KeyV,
            ParsedKey::Letter(b'W') => Code::KeyW,
            ParsedKey::Letter(b'X') => Code::KeyX,
            ParsedKey::Letter(b'Y') => Code::KeyY,
            ParsedKey::Letter(b'Z') => Code::KeyZ,
            ParsedKey::Digit(b'0') => Code::Digit0,
            ParsedKey::Digit(b'1') => Code::Digit1,
            ParsedKey::Digit(b'2') => Code::Digit2,
            ParsedKey::Digit(b'3') => Code::Digit3,
            ParsedKey::Digit(b'4') => Code::Digit4,
            ParsedKey::Digit(b'5') => Code::Digit5,
            ParsedKey::Digit(b'6') => Code::Digit6,
            ParsedKey::Digit(b'7') => Code::Digit7,
            ParsedKey::Digit(b'8') => Code::Digit8,
            ParsedKey::Digit(b'9') => Code::Digit9,
            ParsedKey::Function(1) => Code::F1,
            ParsedKey::Function(2) => Code::F2,
            ParsedKey::Function(3) => Code::F3,
            ParsedKey::Function(4) => Code::F4,
            ParsedKey::Function(5) => Code::F5,
            ParsedKey::Function(6) => Code::F6,
            ParsedKey::Function(7) => Code::F7,
            ParsedKey::Function(8) => Code::F8,
            ParsedKey::Function(9) => Code::F9,
            ParsedKey::Function(10) => Code::F10,
            ParsedKey::Function(11) => Code::F11,
            ParsedKey::Function(12) => Code::F12,
            ParsedKey::Space => Code::Space,
            ParsedKey::Left => Code::ArrowLeft,
            ParsedKey::Right => Code::ArrowRight,
            ParsedKey::Up => Code::ArrowUp,
            ParsedKey::Down => Code::ArrowDown,
            ParsedKey::Plus | ParsedKey::Equal => Code::Equal,
            ParsedKey::Minus => Code::Minus,
            ParsedKey::MediaPlayPause => Code::MediaPlayPause,
            ParsedKey::MediaTrackNext => Code::MediaTrackNext,
            ParsedKey::MediaTrackPrevious => Code::MediaTrackPrevious,
            // `parse_key_token` only constructs A..=Z, 0..=9, and F1..=F12.
            ParsedKey::Letter(_) | ParsedKey::Digit(_) | ParsedKey::Function(_) => {
                unreachable!("invalid ParsedKey value")
            }
        };

        let mods_opt = if mods.is_empty() { None } else { Some(mods) };
        HotKey::new(mods_opt, code)
    }

    fn build_tray_icon() -> (Option<TrayIcon>, HashMap<MenuId, TrayAction>) {
        let mut menu_actions = HashMap::new();

        let item_show = MenuItem::with_id("spotirust.tray.show", "Открыть SpotiRust", true, None);
        let item_toggle =
            MenuItem::with_id("spotirust.tray.toggle", "Пауза / Играть", true, None);
        let item_next =
            MenuItem::with_id("spotirust.tray.next", "Следующий трек", true, None);
        let item_prev =
            MenuItem::with_id("spotirust.tray.prev", "Предыдущий трек", true, None);
        let separator = PredefinedMenuItem::separator();
        let item_quit = MenuItem::with_id("spotirust.tray.quit", "Выход", true, None);

        menu_actions.insert(item_show.id().clone(), TrayAction::ShowWindow);
        menu_actions.insert(item_toggle.id().clone(), TrayAction::TogglePlay);
        menu_actions.insert(item_next.id().clone(), TrayAction::NextTrack);
        menu_actions.insert(item_prev.id().clone(), TrayAction::PrevTrack);
        menu_actions.insert(item_quit.id().clone(), TrayAction::QuitApp);

        let menu = Menu::new();
        let _ = menu.append(&item_show);
        let _ = menu.append(&item_toggle);
        let _ = menu.append(&item_next);
        let _ = menu.append(&item_prev);
        let _ = menu.append(&separator);
        let _ = menu.append(&item_quit);

        let (rgba, width, height) = generate_tray_icon_rgba();
        let icon = Icon::from_rgba(rgba, width, height).ok();

        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("SpotiRust")
            .with_menu_on_left_click(false);
        if let Some(ic) = icon {
            builder = builder.with_icon(ic);
        }

        (builder.build().ok(), menu_actions)
    }

    fn apply_hotkey_bindings(
        manager: &GlobalHotKeyManager,
        bindings: &HotkeyBindings,
        registered: &mut Vec<HotKey>,
        id_map: &mut HashMap<u32, HotkeyAction>,
    ) {
        for hk in registered.drain(..) {
            let _ = manager.unregister(hk);
        }
        id_map.clear();

        if !bindings.enabled {
            return;
        }

        let entries: [(&str, HotkeyAction); 6] = [
            (&bindings.play_pause, HotkeyAction::PlayPause),
            (&bindings.next, HotkeyAction::Next),
            (&bindings.prev, HotkeyAction::Prev),
            (&bindings.like, HotkeyAction::Like),
            (&bindings.vol_up, HotkeyAction::VolUp),
            (&bindings.vol_down, HotkeyAction::VolDown),
        ];

        let mut seen_ids = HashSet::new();
        for (spec, action) in entries {
            let Ok(parsed) = parse_hotkey_spec(spec) else {
                continue;
            };
            let hk = parsed_to_global_hotkey(parsed);
            if !seen_ids.insert(hk.id()) {
                continue;
            }
            if manager.register(hk).is_ok() {
                id_map.insert(hk.id(), action);
                registered.push(hk);
            }
        }
    }

    fn tray_and_hotkeys_thread_main() {
        let (_tray_icon, menu_actions) = build_tray_icon();
        let hotkey_manager = GlobalHotKeyManager::new().ok();

        let mut registered_hotkeys: Vec<HotKey> = Vec::new();
        let mut hotkey_id_map: HashMap<u32, HotkeyAction> = HashMap::new();
        let mut last_applied_bindings: Option<HotkeyBindings> = None;

        if let Some(initial) = take_pending_bindings() {
            if let Some(ref manager) = hotkey_manager {
                apply_hotkey_bindings(
                    manager,
                    &initial,
                    &mut registered_hotkeys,
                    &mut hotkey_id_map,
                );
            }
            last_applied_bindings = Some(initial);
        }

        let menu_rx = MenuEvent::receiver();
        let tray_rx = TrayIconEvent::receiver();
        let hotkey_rx = GlobalHotKeyEvent::receiver();

        loop {
            // Pump all pending Win32 messages on this thread so both `TrayIcon` and
            // `GlobalHotKeyManager` receive tray clicks, context menu selections, and `WM_HOTKEY`.
            let mut msg = MSG::default();
            // SAFETY: Standard Win32 non-blocking message pump for the current thread's queue.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    let _ = DispatchMessageW(&msg);
                }
            }

            if let Some(new_bindings) = take_pending_bindings() {
                if last_applied_bindings.as_ref() != Some(&new_bindings) {
                    if let Some(ref manager) = hotkey_manager {
                        apply_hotkey_bindings(
                            manager,
                            &new_bindings,
                            &mut registered_hotkeys,
                            &mut hotkey_id_map,
                        );
                    }
                    last_applied_bindings = Some(new_bindings);
                }
            }

            while let Ok(ev) = menu_rx.try_recv() {
                if let Some(&action) = menu_actions.get(&ev.id) {
                    push_tray_action(action);
                }
            }

            while let Ok(ev) = tray_rx.try_recv() {
                match ev {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => {
                        push_tray_action(TrayAction::ShowWindow);
                    }
                    _ => {}
                }
            }

            while let Ok(ev) = hotkey_rx.try_recv() {
                if ev.state == HotKeyState::Pressed {
                    if let Some(&action) = hotkey_id_map.get(&ev.id) {
                        push_hotkey_action(action);
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(PUMP_INTERVAL_MS));
        }
    }
}

#[cfg(not(all(not(target_os = "android"), target_os = "windows")))]
mod imp {
    use super::{HotkeyAction, HotkeyBindings, TrayAction};

    pub fn init_tray_and_hotkeys(_initial_bindings: HotkeyBindings) {}

    pub fn update_hotkeys(_bindings: HotkeyBindings) {}

    pub fn poll_tray_actions() -> Vec<TrayAction> {
        Vec::new()
    }

    pub fn poll_hotkey_actions() -> Vec<HotkeyAction> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_normalizes_standard_hotkeys() {
        assert_eq!(validate_hotkey_str("Ctrl+Alt+P").unwrap(), "Ctrl+Alt+P");
        assert_eq!(validate_hotkey_str("ctrl + alt + p").unwrap(), "Ctrl+Alt+P");
        assert_eq!(
            validate_hotkey_str("alt+control+right").unwrap(),
            "Ctrl+Alt+Right"
        );
        assert_eq!(
            validate_hotkey_str("Ctrl+Alt+ArrowLeft").unwrap(),
            "Ctrl+Alt+Left"
        );
        assert_eq!(
            validate_hotkey_str("Ctrl+Alt+ArrowUp").unwrap(),
            "Ctrl+Alt+Up"
        );
        assert_eq!(
            validate_hotkey_str("Ctrl+Alt+ArrowDown").unwrap(),
            "Ctrl+Alt+Down"
        );
        assert_eq!(
            validate_hotkey_str("shift+ctrl+space").unwrap(),
            "Ctrl+Shift+Space"
        );
        assert_eq!(validate_hotkey_str("alt+f9").unwrap(), "Alt+F9");
        assert_eq!(validate_hotkey_str("super+keyl").unwrap(), "Win+L");
        assert_eq!(validate_hotkey_str("meta+digit5").unwrap(), "Win+5");
    }

    #[test]
    fn validates_plus_equal_minus_and_media_keys() {
        assert_eq!(validate_hotkey_str("Ctrl+Plus").unwrap(), "Ctrl+Plus");
        assert_eq!(validate_hotkey_str("Ctrl+Equal").unwrap(), "Ctrl+Equal");
        assert_eq!(validate_hotkey_str("Ctrl+=").unwrap(), "Ctrl+Equal");
        assert_eq!(validate_hotkey_str("Ctrl+Minus").unwrap(), "Ctrl+Minus");
        assert_eq!(validate_hotkey_str("Ctrl+-").unwrap(), "Ctrl+Minus");

        assert_eq!(
            validate_hotkey_str("mediaplaypause").unwrap(),
            "MediaPlayPause"
        );
        assert_eq!(
            validate_hotkey_str("MediaTrackNext").unwrap(),
            "MediaTrackNext"
        );
        assert_eq!(
            validate_hotkey_str("MediaTrackPrevious").unwrap(),
            "MediaTrackPrevious"
        );
        assert_eq!(validate_hotkey_str("F12").unwrap(), "F12");
    }

    #[test]
    fn rejects_invalid_hotkey_specs() {
        assert!(validate_hotkey_str("").is_err());
        assert!(validate_hotkey_str("   ").is_err());
        assert!(validate_hotkey_str("Ctrl+Alt").is_err());
        assert!(validate_hotkey_str("Ctrl+").is_err());
        assert!(validate_hotkey_str("+P").is_err());
        assert!(validate_hotkey_str("Ctrl++P").is_err());
        assert!(validate_hotkey_str("Ctrl+A+B").is_err());
        assert!(validate_hotkey_str("P+Ctrl").is_err());
        assert!(validate_hotkey_str("Ctrl+F13").is_err());
        assert!(validate_hotkey_str("Ctrl+F0").is_err());
        assert!(validate_hotkey_str("Ctrl+UnknownKey").is_err());
        // Regular typing keys require at least one modifier.
        assert!(validate_hotkey_str("P").is_err());
        assert!(validate_hotkey_str("Space").is_err());
        assert!(validate_hotkey_str("Left").is_err());
    }

    #[test]
    fn generates_valid_32x32_rgba_emblem() {
        let (rgba, w, h) = generate_tray_icon_rgba();
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);

        // Top-left corner (0, 0) must be fully transparent.
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);

        // Inside the dark slate circle away from bars (e.g. (16, 4)) must be opaque #0F172A.
        let bg_idx = (4 * 32 + 16) * 4;
        assert_eq!(&rgba[bg_idx..bg_idx + 4], &[15, 23, 42, 255]);

        // Center of the middle equalizer bar (16, 16) must be opaque bright emerald/cyan.
        let bar_idx = (16 * 32 + 16) * 4;
        assert_eq!(rgba[bar_idx + 3], 255);
        assert!(rgba[bar_idx + 1] > 180, "expected bright green channel on center bar");
    }
}
