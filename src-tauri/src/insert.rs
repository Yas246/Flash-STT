//! Insertion de texte par simulation de frappe clavier (SendInput Unicode).
//!
//! Dans ce mode, le presse-papier n'est jamais touché (le mode par défaut
//! est le collage via le presse-papier, voir InsertionMode).
//! Les caractères sont envoyés en UTF-16 (surrogates inclus pour les emoji).

use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
};

pub fn to_utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn send_unit(unit: u16) -> Result<(), String> {
    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: Default::default(),
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE,
                time: 0,
                dwExtraInfo: usize::default(),
            },
        },
    };
    let mut up = down;
    up.Anonymous.ki.dwFlags = KEYEVENTF_UNICODE | KEYEVENTF_KEYUP;
    let sent = unsafe { SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32) };
    if sent != 2 {
        return Err(format!("SendInput a rejeté l'input ({sent}/2)"));
    }
    Ok(())
}

pub fn insert_direct(text: &str) -> Result<(), String> {
    let units = to_utf16_units(text);
    if units.is_empty() {
        return Ok(());
    }
    for (i, unit) in units.iter().enumerate() {
        send_unit(*unit)?;
        // Respiration régulière : laisse les apps à l'autocomplétion traiter le flux.
        if i % 16 == 15 {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_and_accents_encode_to_utf16() {
        assert_eq!(to_utf16_units("ca"), vec![99u16, 97u16]);
        assert_eq!(to_utf16_units("ça").len(), 2); // 'ç' tient dans un u16 BMP
        assert_eq!(to_utf16_units(""), Vec::<u16>::new());
    }

    #[test]
    fn emoji_becomes_surrogate_pair() {
        // 🎉 = U+1F389 → surrogate pair [0xD83C, 0xDF89]
        assert_eq!(to_utf16_units("🎉"), vec![0xD83C_u16, 0xDF89_u16]);
    }
}

/// Envoie une touche virtuelle (down ou up).
fn send_vk(vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY, up: bool) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    };
    let flags = if up { KEYEVENTF_KEYUP } else { Default::default() };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: usize::default(),
            },
        },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    if sent != 1 {
        return Err(format!("SendInput a rejete la touche ({sent}/1)"));
    }
    Ok(())
}

/// Simule Ctrl+V pour coller le presse-papier dans l'app au focus.
pub fn paste_clipboard() -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_V};
    send_vk(VK_CONTROL, false)?;
    std::thread::sleep(Duration::from_millis(20));
    send_vk(VK_V, false)?;
    send_vk(VK_V, true)?;
    std::thread::sleep(Duration::from_millis(20));
    send_vk(VK_CONTROL, true)?;
    Ok(())
}
