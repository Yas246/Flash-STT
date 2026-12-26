//! macOS : événements clavier CoreGraphics. Le système exige l'accord
//! Accessibilité, sinon il ignore les événements sans prévenir.

pub use crate::command::App;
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
    pub fn CFRelease(object: *const c_void);
    pub static kCFBooleanTrue: *const c_void;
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

pub fn post(key: u16, down: bool, flags: u64, text: &[u16]) -> Result<(), String> {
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

pub fn in_front() -> bool {
    use objc2::{class, msg_send, runtime::AnyObject};
    // SAFETY: lecture seule ; un message à un objet nul rend faux.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSRunningApplication), currentApplication];
        msg_send![app, isActive]
    }
}

// ---- L'app à glisser dans la liste Accessibilité ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> *const c_void;
    fn CGRectMakeWithDictionaryRepresentation(dict: *const c_void, rect: *mut Rect) -> bool;
    fn CGEventSourceButtonState(source: i32, button: u32) -> bool;
    static kCGWindowOwnerPID: *const c_void;
    static kCGWindowLayer: *const c_void;
    static kCGWindowBounds: *const c_void;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, i: isize) -> *const c_void;
    fn CFDictionaryGetValue(dict: *const c_void, key: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: *const c_void, kind: isize, out: *mut c_void) -> bool;
}

/// Le `.app` qui tourne. `None` hors d'un paquet (`cargo run`).
pub fn app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// macOS 27.3 a remplacé cette liste par une autre, qui refuse ce qu'on y
/// lâche : là, c'est la demande du système qui sert.
pub fn takes_drop() -> bool {
    version().is_some_and(|v| v < (27, 3))
}

fn version() -> Option<(u32, u32)> {
    let mut buf = [0u8; 32];
    let mut len = buf.len();
    // SAFETY: `buf` et `len` décrivent le même tampon, que le système remplit.
    let r = unsafe { libc::sysctlbyname(c"kern.osproductversion".as_ptr(), buf.as_mut_ptr().cast(), &raw mut len, std::ptr::null_mut(), 0) };
    let words = std::ffi::CStr::from_bytes_until_nul(&buf).ok()?.to_str().ok()?;
    let mut n = words.split('.').map(|p| p.parse().unwrap_or(0));
    (r == 0).then(|| Some((n.next()?, n.next().unwrap_or(0))))?
}

/// Retire l'accord d'une ancienne version : après une mise à jour, la liste
/// montre Flash STT allumé alors que macOS le refuse. N'est appelé que quand
/// l'accord manque, et ne touche que cette app.
pub fn forget_old_grant() {
    use objc2::{class, msg_send, runtime::AnyObject};
    // SAFETY: un message à un objet nul rend nul ; la chaîne est copiée avant
    // de rendre la main.
    let app_id = unsafe {
        let bundle: *mut AnyObject = msg_send![class!(NSBundle), mainBundle];
        let id: *mut AnyObject = msg_send![bundle, bundleIdentifier];
        let words: *const std::ffi::c_char = msg_send![id, UTF8String];
        if words.is_null() {
            return;
        }
        std::ffi::CStr::from_ptr(words).to_string_lossy().into_owned()
    };
    let _ = Command::new("/usr/bin/tccutil").args(["reset", "Accessibility", &app_id]).output();
}

fn is_settings(pid: i32) -> bool {
    let mut buf = [0u8; 4096];
    // Le nom affiché change avec la langue, pas le chemin.
    // SAFETY: le système écrit au plus `buf.len()` octets dans `buf`.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    n > 0 && buf[..n as usize].ends_with(b"/System Settings")
}

/// La fenêtre Réglages Système, si c'est elle qu'on regarde.
pub fn settings_window() -> super::Settings {
    use super::Settings;
    const ON_SCREEN: u32 = 1 | 1 << 4;
    const INT: isize = 9;
    let mut found = Settings::Closed;
    // SAFETY: la liste nous appartient et est relâchée à la fin ; ce qu'on y
    // lit (nombres, cadres) reste valable jusque-là.
    unsafe {
        let list = CGWindowListCopyWindowInfo(ON_SCREEN, 0);
        if list.is_null() {
            return found;
        }
        let mut front = true;
        for i in 0..CFArrayGetCount(list) {
            let w = CFArrayGetValueAtIndex(list, i);
            let int = |key| {
                let (n, mut v) = (CFDictionaryGetValue(w, key), -1i32);
                (!n.is_null() && CFNumberGetValue(n, INT, (&raw mut v).cast())).then_some(v)
            };
            if int(kCGWindowLayer) != Some(0) {
                continue;
            }
            let mut r = Rect::default();
            let bounds = CFDictionaryGetValue(w, kCGWindowBounds);
            if bounds.is_null() || !CGRectMakeWithDictionaryRepresentation(bounds, &raw mut r) || r.w < 300.0 || r.h < 200.0 {
                continue;
            }
            if int(kCGWindowOwnerPID).is_some_and(is_settings) {
                found = if front { Settings::Front([r.x, r.y, r.w, r.h]) } else { Settings::Behind };
                break;
            }
            front = false;
        }
        CFRelease(list);
    }
    found
}

pub fn mouse_down() -> bool {
    // SAFETY: simple question au système (état de la session, bouton gauche).
    unsafe { CGEventSourceButtonState(0, 0) }
}

// ---- Ouvert par le Mac, ou par la personne ? ----

/// Appelle `f` une fois l'app lancée, avec « c'est le démarrage du Mac ». macOS
/// ne le dit pas dans les arguments, seulement dans l'événement d'ouverture,
/// lisible à ce moment-là.
pub fn on_launch(f: impl Fn(bool) + Send + Sync + 'static) {
    use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
    use objc2::{class, msg_send, sel};
    use std::sync::OnceLock;
    type Call = Box<dyn Fn(bool) + Send + Sync>;
    static CALL: OnceLock<Call> = OnceLock::new();
    const PROP_DATA: u32 = u32::from_be_bytes(*b"prdt");
    const AT_LOGIN: u32 = u32::from_be_bytes(*b"lgit");

    extern "C" fn launched(_: &AnyObject, _: Sel, _: *mut AnyObject) {
        // SAFETY: sur le fil principal ; un message à un objet nul rend zéro,
        // et chaque type rendu est celui de la documentation d'AppKit.
        let by_login = unsafe {
            let manager: *mut AnyObject = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
            !event.is_null() && {
                let data: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: PROP_DATA];
                !data.is_null() && {
                    let code: u32 = msg_send![data, enumCodeValue];
                    code == AT_LOGIN
                }
            }
        };
        if let Some(f) = CALL.get() {
            f(by_login);
        }
    }

    if CALL.set(Box::new(f)).is_err() {
        return;
    }
    let Some(mut class) = ClassBuilder::new(c"FlashSttLaunch", class!(NSObject)) else { return };
    // SAFETY: la méthode a la signature d'un observateur ; l'objet n'est
    // jamais relâché, l'observation dure autant que l'app.
    unsafe {
        class.add_method(sel!(launched:), launched as extern "C" fn(_, _, _));
        let class: &AnyClass = class.register();
        let me: *mut AnyObject = msg_send![class, new];
        let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
        let name: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"NSApplicationDidFinishLaunchingNotification".as_ptr()];
        let any: *mut AnyObject = std::ptr::null_mut();
        let () = msg_send![center, addObserver: me, selector: sel!(launched:), name: name, object: any];
    }
}
