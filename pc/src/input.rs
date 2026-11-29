//! Raton, teclado y energia mediante la API de Windows.

use mandopc_core::proto::{Button, Media, Power, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

/// Lo que el servidor puede hacer con el PC. Las pruebas usan una version falsa.
pub trait Input: Send + Sync + 'static {
    fn move_by(&self, dx: i32, dy: i32);
    fn move_to(&self, x: i32, y: i32);
    fn cursor(&self) -> (i32, i32);
    fn button(&self, button: Button, down: bool);
    fn scroll(&self, dx: i32, dy: i32);
    fn text(&self, text: &str);
    fn key(&self, name: &str, mods: u8);
    fn media(&self, key: Media);
    fn power(&self, action: Power);
}

pub struct WindowsInput;

fn send(events: &[INPUT]) {
    if !events.is_empty() {
        // Windows descarta los eventos hacia ventanas de administrador; no hay nada que reintentar.
        unsafe { SendInput(events, std::mem::size_of::<INPUT>() as i32) };
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn keyboard(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn is_extended(vk: VIRTUAL_KEY) -> bool {
    [
        VK_PRIOR,
        VK_NEXT,
        VK_END,
        VK_HOME,
        VK_LEFT,
        VK_UP,
        VK_RIGHT,
        VK_DOWN,
        VK_SNAPSHOT,
        VK_INSERT,
        VK_DELETE,
        VK_LWIN,
        VK_APPS,
        VK_VOLUME_MUTE,
        VK_VOLUME_DOWN,
        VK_VOLUME_UP,
        VK_MEDIA_NEXT_TRACK,
        VK_MEDIA_PREV_TRACK,
        VK_MEDIA_STOP,
        VK_MEDIA_PLAY_PAUSE,
    ]
    .contains(&vk)
}

fn stroke(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    keyboard(vk, 0, flags)
}

pub fn named_key(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "enter" => VK_RETURN,
        "backspace" => VK_BACK,
        "tab" => VK_TAB,
        "esc" => VK_ESCAPE,
        "space" => VK_SPACE,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "end" => VK_END,
        "home" => VK_HOME,
        "left" => VK_LEFT,
        "up" => VK_UP,
        "right" => VK_RIGHT,
        "down" => VK_DOWN,
        "printscreen" => VK_SNAPSHOT,
        "insert" => VK_INSERT,
        "delete" => VK_DELETE,
        "win" => VK_LWIN,
        "menu" => VK_APPS,
        _ => {
            let number: u16 = name.strip_prefix('f')?.parse().ok()?;
            if !(1..=12).contains(&number) {
                return None;
            }
            VIRTUAL_KEY(VK_F1.0 + number - 1)
        }
    })
}

/// Eventos para escribir texto Unicode tal cual, sin depender de la distribucion del teclado.
fn text_events(text: &str) -> Vec<INPUT> {
    let mut events = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        let special = match unit {
            0x0A => Some(VK_RETURN),
            0x09 => Some(VK_TAB),
            0x08 => Some(VK_BACK),
            0x0D => continue,
            _ => None,
        };
        match special {
            Some(vk) => events.extend([stroke(vk, false), stroke(vk, true)]),
            None => events.extend([
                keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
                keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ]),
        }
    }
    events
}

impl Input for WindowsInput {
    fn move_by(&self, dx: i32, dy: i32) {
        send(&[mouse(MOUSEEVENTF_MOVE, dx, dy, 0)]);
    }

    fn move_to(&self, x: i32, y: i32) {
        // Falla con el escritorio bloqueado; no hay nada que hacer en ese caso.
        let _ = unsafe { SetCursorPos(x, y) };
    }

    fn cursor(&self) -> (i32, i32) {
        let mut point = POINT::default();
        let _ = unsafe { GetCursorPos(&mut point) };
        (point.x, point.y)
    }

    fn button(&self, button: Button, down: bool) {
        let flags = match (button, down) {
            (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (Button::Left, false) => MOUSEEVENTF_LEFTUP,
            (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
            (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        send(&[mouse(flags, 0, 0, 0)]);
    }

    fn scroll(&self, dx: i32, dy: i32) {
        if dy != 0 {
            send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, dy)]);
        }
        if dx != 0 {
            send(&[mouse(MOUSEEVENTF_HWHEEL, 0, 0, dx)]);
        }
    }

    fn text(&self, text: &str) {
        for chunk in text_events(text).chunks(100) {
            send(chunk);
        }
    }

    fn key(&self, name: &str, mods: u8) {
        let vk = match named_key(name) {
            Some(vk) => vk,
            None => {
                let mut units = name.encode_utf16();
                let (Some(unit), None) = (units.next(), units.next()) else { return };
                let scanned = unsafe { VkKeyScanW(unit) };
                if scanned == -1 {
                    return;
                }
                VIRTUAL_KEY((scanned & 0xff) as u16)
            }
        };
        let held: Vec<VIRTUAL_KEY> =
            [(MOD_CTRL, VK_CONTROL), (MOD_ALT, VK_MENU), (MOD_SHIFT, VK_SHIFT), (MOD_WIN, VK_LWIN)]
                .into_iter()
                .filter(|(bit, _)| mods & bit != 0)
                .map(|(_, vk)| vk)
                .collect();
        let mut events: Vec<INPUT> = held.iter().map(|&m| stroke(m, false)).collect();
        events.extend([stroke(vk, false), stroke(vk, true)]);
        events.extend(held.iter().rev().map(|&m| stroke(m, true)));
        send(&events);
    }

    fn media(&self, key: Media) {
        let vk = match key {
            Media::PlayPause => VK_MEDIA_PLAY_PAUSE,
            Media::Next => VK_MEDIA_NEXT_TRACK,
            Media::Prev => VK_MEDIA_PREV_TRACK,
            Media::Stop => VK_MEDIA_STOP,
            Media::Mute => VK_VOLUME_MUTE,
            Media::VolUp => VK_VOLUME_UP,
            Media::VolDown => VK_VOLUME_DOWN,
        };
        send(&[stroke(vk, false), stroke(vk, true)]);
    }

    fn power(&self, action: Power) {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let shutdown = |args: &[&str]| {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            let program = format!(r"{root}\System32\shutdown.exe");
            let _ = std::process::Command::new(program).args(args).creation_flags(NO_WINDOW).status();
        };
        match action {
            Power::Lock => {
                let _ = unsafe { LockWorkStation() };
            }
            Power::Sleep => {
                unsafe { SetSuspendState(false, false, false) };
            }
            // 15 s de margen para cancelarlo desde el movil.
            Power::Shutdown => shutdown(&["/s", "/t", "15"]),
            Power::Restart => shutdown(&["/r", "/t", "15"]),
            Power::Cancel => shutdown(&["/a"]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_text() {
        assert_eq!(named_key("f5"), Some(VK_F5));
        assert_eq!(named_key("f13"), None);
        assert_eq!(named_key("c"), None);
        // Un emoji son dos unidades UTF-16: cuatro eventos. "\r" se ignora.
        assert_eq!(text_events("😀\r\n").len(), 6);
    }
}
