//! Windows : frappe Unicode et collage par SendInput, sons par winmm.

use super::Local;
use crate::command::App;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};

fn key(vk: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

fn send(inputs: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) } as usize;
    if sent == inputs.len() {
        Ok(())
    } else {
        Err(format!("Windows a refusé la frappe ({sent}/{})", inputs.len()))
    }
}

pub fn can_type() -> bool {
    true
}

pub fn in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: simple lecture ; une fenêtre absente laisse `pid` à zéro.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&raw mut pid)) };
    pid == std::process::id()
}

pub fn open_typing_settings() {}
/// Windows laisse toute app écrire : rien à demander.
pub fn ask_to_type() {}
pub fn open_mic_settings() {
    let _ = Command::new("explorer.exe").arg("ms-settings:privacy-microphone").spawn();
}

pub fn keystrokes(units: &[u16]) -> Vec<Vec<u16>> {
    units.iter().map(|u| vec![*u]).collect()
}

pub fn type_units(units: &[u16]) -> Result<(), String> {
    let none = VIRTUAL_KEY::default();
    let inputs: Vec<INPUT> = units
        .iter()
        .flat_map(|&u| [key(none, u, KEYEVENTF_UNICODE), key(none, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)])
        .collect();
    send(&inputs)
}

/// Lancer une commande sans faire clignoter de console.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Le menu Démarrer, apps du Microsoft Store comprises, avec les noms affichés.
pub fn list_apps() -> Vec<App> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + \"`t\" + $_.AppID }";
    let out = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).creation_flags(CREATE_NO_WINDOW).output();
    let Ok(out) = out else { return Vec::new() };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_once('\t')).map(|(name, id)| App::new(name, &[], id.trim())).collect()
}

pub fn open_app(target: &str) -> Result<(), String> {
    // L'Explorateur rend un code d'erreur même quand tout va bien.
    Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{target}")).spawn().map(drop).map_err(|e| e.to_string())
}

pub fn paste_clipboard() -> Result<(), String> {
    let down = KEYBD_EVENT_FLAGS::default();
    send(&[key(VK_CONTROL, 0, down)])?;
    std::thread::sleep(Duration::from_millis(20));
    send(&[key(VK_V, 0, down), key(VK_V, 0, KEYEVENTF_KEYUP)])?;
    std::thread::sleep(Duration::from_millis(20));
    send(&[key(VK_CONTROL, 0, KEYEVENTF_KEYUP)])
}

/// Joue un WAV en mémoire jusqu'au bout.
pub fn play_wav(wav: &[u8], _rate: u32) -> Result<(), String> {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_SYNC};
    use windows::core::PCWSTR;
    let ok = unsafe { PlaySoundW(PCWSTR::from_raw(wav.as_ptr().cast()), None, SND_MEMORY | SND_SYNC) };
    if ok.as_bool() { Ok(()) } else { Err("PlaySound a échoué".into()) }
}

fn local(t: SYSTEMTIME) -> Local {
    Local {
        year: i32::from(t.wYear),
        month: u32::from(t.wMonth),
        day: u32::from(t.wDay),
        hour: u32::from(t.wHour),
        minute: u32::from(t.wMinute),
        second: u32::from(t.wSecond),
    }
}

pub fn local_now() -> Local {
    local(unsafe { GetLocalTime() })
}

pub fn utc_to_local(secs: i64) -> Local {
    // FILETIME : intervalles de 100 ns depuis 1601.
    let ticks = ((secs + 11_644_473_600) * 10_000_000) as u64;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut here);
    }
    local(here)
}

/// Événement nommé, partagé par toutes les copies de l'app : la première le
/// crée, une seconde le signale puis s'arrête.
fn open_event(id: &str) -> Option<(windows::Win32::Foundation::HANDLE, bool)> {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateEventW;
    use windows::core::HSTRING;
    unsafe {
        let event = CreateEventW(None, false, false, &HSTRING::from(format!("Local\\{id}.open"))).ok()?;
        Some((event, GetLastError() == ERROR_ALREADY_EXISTS))
    }
}

/// `false` : une autre copie tourne déjà, elle vient d'être prévenue. La
/// poignée reste ouverte jusqu'à la fin : c'est elle qui marque la présence.
pub fn first_instance(id: &str) -> bool {
    match open_event(id) {
        Some((event, true)) => {
            unsafe {
                let _ = windows::Win32::System::Threading::SetEvent(event);
            }
            false
        }
        _ => true,
    }
}

pub fn on_second_launch(id: &str, open: impl Fn() + Send + 'static) {
    use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
    let id = id.to_string();
    std::thread::spawn(move || {
        let Some((event, _)) = open_event(&id) else { return };
        loop {
            unsafe { WaitForSingleObject(event, INFINITE) };
            open();
        }
    });
}
