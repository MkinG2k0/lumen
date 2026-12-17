//! Исполнитель действий (хоткеи через SendInput, медиа, кнопки мыши, системные, Lumen) и определение активного .exe.

use std::path::Path;
use std::sync::mpsc;
use std::thread;

use tauri::AppHandle;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP, VK_NEXT,
    VK_NUMPAD0, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP,
    VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::config::{ActionSpec, MediaCommand, MouseBtn, SystemCommand};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyStep {
    pub vk: u16,
    pub extended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySequence {
    pub modifiers: Vec<KeyStep>,
    pub key: KeyStep,
}

pub fn parse_hotkey_tokens(raw: &str) -> Option<HotkeySequence> {
    let parts: Vec<&str> = raw
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key_step = None;

    for part in parts {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "super" | "win" | "meta" | "cmd" | "command" => super_key = true,
            other => {
                if key_step.is_none() {
                    key_step = token_to_key_step(other);
                }
            }
        }
    }

    let key = key_step?;
    let mut modifiers = Vec::new();
    if ctrl {
        modifiers.push(KeyStep {
            vk: VK_LCONTROL.0,
            extended: false,
        });
    }
    if alt {
        modifiers.push(KeyStep {
            vk: VK_LMENU.0,
            extended: false,
        });
    }
    if shift {
        modifiers.push(KeyStep {
            vk: VK_LSHIFT.0,
            extended: false,
        });
    }
    if super_key {
        modifiers.push(KeyStep {
            vk: VK_LWIN.0,
            extended: true,
        });
    }

    Some(HotkeySequence { modifiers, key })
}

fn token_to_key_step(raw: &str) -> Option<KeyStep> {
    let token = raw.strip_prefix("key").unwrap_or(raw);
    match token {
        "arrowleft" | "left" => Some(KeyStep {
            vk: VK_LEFT.0,
            extended: true,
        }),
        "arrowup" | "up" => Some(KeyStep {
            vk: VK_UP.0,
            extended: true,
        }),
        "arrowright" | "right" => Some(KeyStep {
            vk: VK_RIGHT.0,
            extended: true,
        }),
        "arrowdown" | "down" => Some(KeyStep {
            vk: VK_DOWN.0,
            extended: true,
        }),
        "pageup" | "pgup" => Some(KeyStep {
            vk: VK_PRIOR.0,
            extended: true,
        }),
        "pagedown" | "pgdn" => Some(KeyStep {
            vk: VK_NEXT.0,
            extended: true,
        }),
        "home" => Some(KeyStep {
            vk: VK_HOME.0,
            extended: true,
        }),
        "end" => Some(KeyStep {
            vk: VK_END.0,
            extended: true,
        }),
        "insert" | "ins" => Some(KeyStep {
            vk: VK_INSERT.0,
            extended: true,
        }),
        "delete" | "del" => Some(KeyStep {
            vk: VK_DELETE.0,
            extended: true,
        }),
        "printscreen" | "prtsc" => Some(KeyStep {
            vk: VK_SNAPSHOT.0,
            extended: true,
        }),
        "space" => Some(KeyStep {
            vk: VK_SPACE.0,
            extended: false,
        }),
        "enter" | "return" => Some(KeyStep {
            vk: VK_RETURN.0,
            extended: false,
        }),
        "tab" => Some(KeyStep {
            vk: VK_TAB.0,
            extended: false,
        }),
        "escape" | "esc" => Some(KeyStep {
            vk: VK_ESCAPE.0,
            extended: false,
        }),
        "backspace" => Some(KeyStep {
            vk: VK_BACK.0,
            extended: false,
        }),
        "capslock" => Some(KeyStep {
            vk: VK_CAPITAL.0,
            extended: false,
        }),
        "-" | "minus" => Some(KeyStep {
            vk: 0xbd,
            extended: false,
        }),
        "=" | "equal" => Some(KeyStep {
            vk: 0xbb,
            extended: false,
        }),
        "[" | "bracketleft" => Some(KeyStep {
            vk: 0xdb,
            extended: false,
        }),
        "]" | "bracketright" => Some(KeyStep {
            vk: 0xdd,
            extended: false,
        }),
        ";" | "semicolon" => Some(KeyStep {
            vk: 0xba,
            extended: false,
        }),
        "'" | "quote" => Some(KeyStep {
            vk: 0xde,
            extended: false,
        }),
        "`" | "backquote" => Some(KeyStep {
            vk: 0xc0,
            extended: false,
        }),
        "\\" | "backslash" => Some(KeyStep {
            vk: 0xdc,
            extended: false,
        }),
        "," | "comma" => Some(KeyStep {
            vk: 0xbc,
            extended: false,
        }),
        "." | "period" => Some(KeyStep {
            vk: 0xbe,
            extended: false,
        }),
        "/" | "slash" => Some(KeyStep {
            vk: 0xbf,
            extended: false,
        }),
        other if other.len() == 1 => {
            let b = other.as_bytes()[0];
            if b.is_ascii_alphabetic() {
                Some(KeyStep {
                    vk: u16::from(b.to_ascii_uppercase()),
                    extended: false,
                })
            } else if b.is_ascii_digit() {
                Some(KeyStep {
                    vk: u16::from(b),
                    extended: false,
                })
            } else {
                None
            }
        }
        other if other.starts_with('f') => {
            let n: u16 = other[1..].parse().ok()?;
            (1..=24).contains(&n).then_some(KeyStep {
                vk: 0x70 + (n - 1),
                extended: false,
            })
        }
        other if other.starts_with("numpad") => {
            let n: u16 = other.strip_prefix("numpad")?.parse().ok()?;
            (n <= 9).then_some(KeyStep {
                vk: VK_NUMPAD0.0 + n,
                extended: false,
            })
        }
        _ => None,
    }
}

fn kbd_input(step: KeyStep, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if step.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let scan = unsafe { MapVirtualKeyW(u32::from(step.vk), MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(step.vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_inputs(inputs: &[INPUT]) -> u32 {
    if inputs.is_empty() {
        return 0;
    }
    unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) }
}

pub fn send_hotkey(seq: &HotkeySequence) {
    let mut inputs = Vec::with_capacity(seq.modifiers.len() * 2 + 2);
    for m in &seq.modifiers {
        inputs.push(kbd_input(*m, false));
    }
    inputs.push(kbd_input(seq.key, false));
    inputs.push(kbd_input(seq.key, true));
    for m in seq.modifiers.iter().rev() {
        inputs.push(kbd_input(*m, true));
    }
    let sent = send_inputs(&inputs) as usize;
    if sent > 0 && sent < inputs.len() {
        let mut cleanup = Vec::new();
        let mods_len = seq.modifiers.len();
        if sent > mods_len && sent <= mods_len + 1 {
            cleanup.push(kbd_input(seq.key, true));
        }
        let pressed_mods = sent.min(mods_len);
        let released_mods = sent.saturating_sub(mods_len + 2);
        for m in seq.modifiers[..pressed_mods].iter().rev().skip(released_mods) {
            cleanup.push(kbd_input(*m, true));
        }
        let _ = send_inputs(&cleanup);
    }
}

pub fn send_media(cmd: MediaCommand) {
    if crate::features::audio::volume_osd::is_enabled() {
        match cmd {
            MediaCommand::VolumeUp => {
                crate::features::audio::volume_osd::trigger_up();
                return;
            }
            MediaCommand::VolumeDown => {
                crate::features::audio::volume_osd::trigger_down();
                return;
            }
            MediaCommand::Mute => {
                crate::features::audio::volume_osd::trigger_mute();
                return;
            }
            _ => {}
        }
    }
    let vk = match cmd {
        MediaCommand::PlayPause => VK_MEDIA_PLAY_PAUSE.0,
        MediaCommand::NextTrack => VK_MEDIA_NEXT_TRACK.0,
        MediaCommand::PrevTrack => VK_MEDIA_PREV_TRACK.0,
        MediaCommand::Stop => VK_MEDIA_STOP.0,
        MediaCommand::VolumeUp => VK_VOLUME_UP.0,
        MediaCommand::VolumeDown => VK_VOLUME_DOWN.0,
        MediaCommand::Mute => VK_VOLUME_MUTE.0,
    };
    let step = KeyStep { vk, extended: true };
    send_inputs(&[kbd_input(step, false), kbd_input(step, true)]);
}

pub fn send_mouse_button(btn: MouseBtn) {
    let (down, up, data) = match btn {
        MouseBtn::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0u32),
        MouseBtn::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0u32),
        MouseBtn::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0u32),
        MouseBtn::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1u32),
        MouseBtn::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2u32),
    };
    let make = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_inputs(&[make(down), make(up)]);
}

pub fn send_vertical_scroll(delta: i32) {
    if delta == 0 {
        return;
    }
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_inputs(&[input]);
}

pub fn send_horizontal_scroll(delta: i32) {
    if delta == 0 {
        return;
    }
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_HWHEEL,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_inputs(&[input]);
}

pub fn execute_action(app: Option<&AppHandle>, action: &ActionSpec) {
    match action {
        ActionSpec::None
        | ActionSpec::Default
        | ActionSpec::GShift
        | ActionSpec::DpiCycle
        | ActionSpec::DpiUp
        | ActionSpec::DpiDown
        | ActionSpec::DpiShift { .. }
        | ActionSpec::SwitchHost { .. }
        | ActionSpec::Gesture { .. }
        | ActionSpec::RadialMenu { .. } => {}
        ActionSpec::Hotkey { keys } => {
            if let Some(seq) = parse_hotkey_tokens(keys) {
                send_hotkey(&seq);
            }
        }
        ActionSpec::Media { command } => send_media(*command),
        ActionSpec::MouseButton { button } => send_mouse_button(*button),
        ActionSpec::System { command } => {
            let keys = match command {
                SystemCommand::ShowDesktop => "super+d",
                SystemCommand::TaskView => "super+tab",
                SystemCommand::LockScreen => "super+l",
                SystemCommand::SwitchDesktopLeft => "ctrl+super+arrowleft",
                SystemCommand::SwitchDesktopRight => "ctrl+super+arrowright",
            };
            if let Some(seq) = parse_hotkey_tokens(keys) {
                send_hotkey(&seq);
            }
        }
        ActionSpec::Lumen { action } => {
            if let Some(app) = app {
                crate::shell::hotkeys::dispatch(app, action);
            }
        }
    }
}

pub fn foreground_exe_name() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let path = crate::shell::dock::win32::process_path(pid)?;
    let name = Path::new(&path)
        .file_name()?
        .to_string_lossy()
        .to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

enum RunnerMsg {
    Run(ActionSpec),
    VScroll(i32),
    HScroll(i32),
    Stop,
}

pub struct ActionRunner {
    tx: mpsc::Sender<RunnerMsg>,
    join: Option<thread::JoinHandle<()>>,
}

impl ActionRunner {
    pub fn start(app: Option<AppHandle>) -> Self {
        let (tx, rx) = mpsc::channel();
        let join = thread::Builder::new()
            .name("lumen-peripheral-actions".into())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    match msg {
                        RunnerMsg::Run(action) => execute_action(app.as_ref(), &action),
                        RunnerMsg::VScroll(delta) => send_vertical_scroll(delta),
                        RunnerMsg::HScroll(delta) => send_horizontal_scroll(delta),
                        RunnerMsg::Stop => break,
                    }
                }
            })
            .ok();
        Self { tx, join }
    }

    pub fn dispatch(&self, action: ActionSpec) {
        let _ = self.tx.send(RunnerMsg::Run(action));
    }

    pub fn vscroll(&self, delta: i32) {
        let _ = self.tx.send(RunnerMsg::VScroll(delta));
    }

    pub fn hscroll(&self, delta: i32) {
        let _ = self.tx.send(RunnerMsg::HScroll(delta));
    }

    pub fn stop(mut self) {
        let _ = self.tx.send(RunnerMsg::Stop);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_win_arrow_and_page_chords() {
        let left = parse_hotkey_tokens("super+arrowleft").expect("left");
        assert_eq!(
            left.modifiers,
            vec![KeyStep {
                vk: VK_LWIN.0,
                extended: true
            }]
        );
        assert_eq!(
            left.key,
            KeyStep {
                vk: VK_LEFT.0,
                extended: true
            }
        );

        let pgup = parse_hotkey_tokens("Win + PgUp").expect("pgup");
        assert_eq!(
            pgup.key,
            KeyStep {
                vk: VK_PRIOR.0,
                extended: true
            }
        );

        let show_desktop = parse_hotkey_tokens("super+d").expect("win+d");
        assert_eq!(
            show_desktop.key,
            KeyStep {
                vk: u16::from(b'D'),
                extended: false
            }
        );

        let ocr = parse_hotkey_tokens("ctrl+shift+t").expect("ctrl+shift+t");
        assert_eq!(ocr.modifiers.len(), 2);
        assert_eq!(
            ocr.key,
            KeyStep {
                vk: u16::from(b'T'),
                extended: false
            }
        );

        let f12 = parse_hotkey_tokens("f12").expect("f12");
        assert!(f12.modifiers.is_empty());
        assert_eq!(
            f12.key,
            KeyStep {
                vk: 0x7b,
                extended: false
            }
        );

        assert!(parse_hotkey_tokens("").is_none());
        assert!(parse_hotkey_tokens("ctrl+unknown_key_xyz").is_none());
    }

    #[test]
    fn uses_side_specific_left_modifiers_for_alt_ctrl_shift() {
        let alt_v = parse_hotkey_tokens("alt+v").expect("alt+v");
        assert_eq!(
            alt_v.modifiers,
            vec![KeyStep {
                vk: VK_LMENU.0,
                extended: false,
            }]
        );

        let ctrl_shift_t = parse_hotkey_tokens("ctrl+shift+t").expect("ctrl+shift+t");
        assert_eq!(
            ctrl_shift_t.modifiers,
            vec![
                KeyStep {
                    vk: VK_LCONTROL.0,
                    extended: false,
                },
                KeyStep {
                    vk: VK_LSHIFT.0,
                    extended: false,
                },
            ]
        );
    }
}
