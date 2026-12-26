//! macOS : événements clavier CoreGraphics. Le système exige l'accord
//! Accessibilité, sinon il ignore les événements sans prévenir.

use crate::command::App;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

type EventRef = *mut c_void;
/// `kCGHIDEventTap`.
const HID_TAP: u32 = 0;
/// `kCGEventFlagMaskCommand`.
const COMMAND: u64 = 1 << 20;
/// `kVK_ANSI_V`.
const KEY_V: u16 = 9;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: *const c_void;
    fn CGEventCreateKeyboardEvent(source: *mut c_void, key: u16, down: bool) -> EventRef;
    fn CGEventKeyboardSetUnicodeString(event: EventRef, len: usize, chars: *const u16);
    fn CGEventSetFlags(event: EventRef, flags: u64);
    fn CGEventPost(tap: u32, event: EventRef);
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: isize,
        key_calls: *const c_void,
        value_calls: *const c_void,
    ) -> *const c_void;
}

fn post(key: u16, down: bool, flags: u64, text: &[u16]) -> Result<(), String> {
    // SAFETY: l'événement est créé, utilisé et relâché ici ; `text` vit
    // pendant l'appel et CoreGraphics en fait une copie.
    unsafe {
        let event = CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, down);
        if event.is_null() {
            return Err("macOS a refusé l'événement clavier".into());
        }
        // Toujours fixés : sinon l'événement hérite des touches encore
        // enfoncées du raccourci (Ctrl, Maj).
        CGEventSetFlags(event, flags);
        if !text.is_empty() {
            CGEventKeyboardSetUnicodeString(event, text.len(), text.as_ptr());
        }
        CGEventPost(HID_TAP, event);
        CFRelease(event);
    }
    Ok(())
}

pub fn can_type() -> bool {
    // SAFETY: simple question au système, sans argument.
    unsafe { AXIsProcessTrusted() }
}

/// Sans cette demande, l'app n'apparaît pas dans la liste Accessibilité.
pub fn ask_to_type() {
    // SAFETY: un dictionnaire d'une paire de constantes du système, relâché
    // après l'appel.
    unsafe {
        let (key, yes) = (kAXTrustedCheckOptionPrompt, kCFBooleanTrue);
        let options = CFDictionaryCreate(
            std::ptr::null(),
            &raw const key,
            &raw const yes,
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        AXIsProcessTrustedWithOptions(options);
        if !options.is_null() {
            CFRelease(options);
        }
    }
}

pub fn open_mic_settings() {
    let _ = Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone").spawn();
}

pub fn open_typing_settings() {
    let _ = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

pub fn keystrokes(units: &[u16]) -> Vec<Vec<u16>> {
    super::whole_chars(units)
}

pub fn type_units(units: &[u16]) -> Result<(), String> {
    post(0, true, 0, units)?;
    post(0, false, 0, units)
}

const SYSTEM_APPS: &str = "/System/Applications";

/// Les dossiers d'apps, un niveau de sous-dossier compris.
pub fn list_apps() -> Vec<App> {
    let mut found = vec![App::new("Finder", &[], "/System/Library/CoreServices/Finder.app")];
    let home = std::env::var("HOME").map(|h| format!("{h}/Applications")).unwrap_or_default();
    for dir in ["/Applications", SYSTEM_APPS, &home] {
        for path in entries(Path::new(dir)) {
            if path.extension().is_some_and(|e| e == "app") {
                found.extend(app(&path));
            } else if path.is_dir() {
                found.extend(entries(&path).iter().filter(|p| p.extension().is_some_and(|e| e == "app")).filter_map(|p| app(p)));
            }
        }
    }
    found
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn app(path: &Path) -> Option<App> {
    let name = path.file_stem()?.to_str()?;
    // Les apps d'Apple ont un nom français, rangé à part : Calculatrice, Plans.
    let french = path.starts_with(SYSTEM_APPS).then(|| french_name(path)).flatten();
    let others: Vec<&str> = match name {
        "System Settings" => vec!["Réglages", "Réglages Système", "Paramètres"],
        _ => french.iter().map(String::as_str).collect(),
    };
    Some(App::new(name, &others, path.to_str()?))
}

fn french_name(path: &Path) -> Option<String> {
    let table = path.join("Contents/Resources/InfoPlist.loctable");
    let out = Command::new("plutil").args(["-extract", "fr.CFBundleDisplayName", "raw"]).arg(table).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn open_app(target: &str) -> Result<(), String> {
    let done = Command::new("open").arg(target).status().map_err(|e| e.to_string())?;
    done.success().then_some(()).ok_or_else(|| format!("macOS n'a pas pu ouvrir {target}"))
}

pub fn paste_clipboard() -> Result<(), String> {
    post(KEY_V, true, COMMAND, &[])?;
    std::thread::sleep(Duration::from_millis(20));
    post(KEY_V, false, COMMAND, &[])
}
