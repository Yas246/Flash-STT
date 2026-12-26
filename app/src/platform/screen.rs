//! macOS : lire ce qui est à l'écran et agir dessus, par l'accord
//! Accessibilité. Rien n'est photographié : on lit les noms des boutons, des
//! liens et des champs de l'app devant, comme un lecteur d'écran.

use super::macos::{App, CFRelease, Rect, kCFBooleanTrue, post};
use crate::command::{Key, Shortcut, closeness};
use std::ffi::{CString, c_char, c_void};
use std::process::Command;
use std::time::{Duration, Instant};

type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, name: Ref, out: *mut Ref) -> i32;
    fn AXUIElementSetAttributeValue(element: Ref, name: Ref, value: Ref) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(element: Ref, names: Ref, options: u32, out: *mut Ref) -> i32;
    fn AXUIElementPerformAction(element: Ref, action: Ref) -> i32;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> bool;
    fn AXValueGetTypeID() -> usize;
    fn CGEventCreateKeyboardEvent(source: *mut c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventKeyboardGetUnicodeString(event: *mut c_void, max: usize, len: *mut usize, out: *mut u16);
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventCreateMouseEvent(source: *mut c_void, kind: u32, at: Point, button: u32) -> *mut c_void;
    fn CGEventPost(tap: u32, event: *mut c_void);
}
unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}
// NSWorkspace, et la lecture du clavier de la personne, en ont besoin.
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(object: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetCString(text: Ref, out: *mut c_char, size: isize, encoding: u32) -> bool;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, i: isize) -> Ref;
    fn CFRetain(object: Ref) -> Ref;
    fn CFArrayCreate(allocator: Ref, values: *const Ref, count: isize, calls: *const c_void) -> Ref;
    static kCFTypeArrayCallBacks: c_void;
}

const UTF8: u32 = 0x0800_0100;
const COMMAND: u64 = 1 << 20;
const SHIFT: u64 = 1 << 17;
const CONTROL: u64 = 1 << 18;

/// Un objet CoreFoundation qui nous appartient.
struct Owned(Ref);
// SAFETY: références comptées de façon atomique, et l'API d'accessibilité
// s'appelle depuis n'importe quel fil ; un seul s'en sert à la fois.
unsafe impl Send for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: construit seulement à partir d'une référence non nulle à nous.
        unsafe { CFRelease(self.0) }
    }
}

fn cf(text: &str) -> Option<Owned> {
    let text = CString::new(text).ok()?;
    // SAFETY: chaîne terminée par un zéro, copiée par le système.
    let s = unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) };
    (!s.is_null()).then(|| Owned(s))
}

fn get(of: &Owned, name: &str) -> Option<Owned> {
    let name = cf(name)?;
    let mut out: Ref = std::ptr::null();
    // SAFETY: deux objets vivants ; la valeur rendue nous appartient.
    let r = unsafe { AXUIElementCopyAttributeValue(of.0, name.0, &raw mut out) };
    (!out.is_null()).then(|| Owned(out)).filter(|_| r == 0)
}

fn words(of: &Owned, name: &str) -> Option<String> {
    text_of(&get(of, name)?)
}

fn text_of(v: &Owned) -> Option<String> {
    let mut buf = [0u8; 2048];
    // SAFETY: le type est vérifié, et le système n'écrit pas au-delà du tampon.
    let ok = unsafe { CFGetTypeID(v.0) == CFStringGetTypeID() && CFStringGetCString(v.0, buf.as_mut_ptr().cast(), buf.len() as isize, UTF8) };
    let text = std::ffi::CStr::from_bytes_until_nul(&buf).ok().filter(|_| ok)?.to_string_lossy().trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn list(of: &Owned, name: &str) -> Vec<Owned> {
    get(of, name).map(|v| items_of(&v)).unwrap_or_default()
}

fn items_of(v: &Owned) -> Vec<Owned> {
    // SAFETY: le type est vérifié ; chaque élément est retenu avant que la
    // liste ne soit relâchée.
    unsafe {
        if CFGetTypeID(v.0) != CFArrayGetTypeID() {
            return Vec::new();
        }
        (0..CFArrayGetCount(v.0)).map(|i| Owned(CFRetain(CFArrayGetValueAtIndex(v.0, i)))).collect()
    }
}

fn act(on: &Owned, action: &str) -> bool {
    // SAFETY: deux objets vivants.
    cf(action).is_some_and(|a| unsafe { AXUIElementPerformAction(on.0, a.0) } == 0)
}

fn turn_on(of: &Owned, name: &str) -> bool {
    // SAFETY: deux objets vivants et une constante du système.
    cf(name).is_some_and(|n| unsafe { AXUIElementSetAttributeValue(of.0, n.0, kCFBooleanTrue) } == 0)
}

fn frame(of: &Owned) -> Option<Rect> {
    frame_of(&get(of, "AXPosition")?, &get(of, "AXSize")?)
}

fn frame_of(at: &Owned, size: &Owned) -> Option<Rect> {
    let mut r = Rect::default();
    let (mut p, mut s) = (Point::default(), Point::default());
    // SAFETY: types vérifiés ; 1 est un point, 2 une taille, deux `double`.
    let ok = unsafe {
        CFGetTypeID(at.0) == AXValueGetTypeID()
            && CFGetTypeID(size.0) == AXValueGetTypeID()
            && AXValueGetValue(at.0, 1, (&raw mut p).cast())
            && AXValueGetValue(size.0, 2, (&raw mut s).cast())
    };
    (r.x, r.y, r.w, r.h) = (p.x, p.y, s.x, s.y);
    ok.then_some(r)
}

// ---- L'app devant ----

/// Le processus et le chemin de l'app qu'on regarde.
pub fn front() -> Option<(i32, String)> {
    use objc2::{class, msg_send, rc::autoreleasepool, runtime::AnyObject};
    // SAFETY: lecture seule ; un message à un objet nul rend nul, et le texte
    // est copié avant la fin du bloc.
    autoreleasepool(|_| unsafe {
        let space: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *mut AnyObject = msg_send![space, frontmostApplication];
        if app.is_null() {
            return None;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        let url: *mut AnyObject = msg_send![app, bundleURL];
        let path: *mut AnyObject = msg_send![url, path];
        let text: *const c_char = msg_send![path, UTF8String];
        let path = if text.is_null() { String::new() } else { std::ffi::CStr::from_ptr(text).to_string_lossy().into_owned() };
        Some((pid, path))
    })
}

/// Attend que l'app ouverte soit devant, prête à recevoir la suite.
pub fn wait_for(app: &App) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(8);
    while Instant::now() < end {
        if let Some((pid, _)) = front().filter(|(_, path)| path.trim_end_matches('/') == app.target) {
            // Sans l'accord, les fenêtres ne se lisent pas : être devant suffit.
            if !super::can_type() || window(pid).is_some() {
                std::thread::sleep(Duration::from_millis(250));
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    Err(format!("{} n'est pas encore prête", app.name))
}

/// Ferme l'app comme « Quitter » : elle peut demander d'enregistrer.
pub fn quit(app: &App) -> Result<(), String> {
    use objc2::{class, msg_send, rc::autoreleasepool, runtime::AnyObject};
    let path = CString::new(app.target.as_str()).map_err(|e| e.to_string())?;
    // SAFETY: lecture d'une liste du système, puis sa demande polie de quitter.
    let asked = autoreleasepool(|_| unsafe {
        let wanted: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
        let space: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let all: *mut AnyObject = msg_send![space, runningApplications];
        let n: usize = msg_send![all, count];
        (0..n).any(|i| {
            let one: *mut AnyObject = msg_send![all, objectAtIndex: i];
            let url: *mut AnyObject = msg_send![one, bundleURL];
            let path: *mut AnyObject = msg_send![url, path];
            if path.is_null() {
                return false;
            }
            let same: bool = msg_send![path, isEqualToString: wanted];
            same && msg_send![one, terminate]
        })
    });
    asked.then_some(()).ok_or_else(|| format!("{} n'est pas ouverte", app.name))
}

// ---- Trouver et cliquer ----

fn application(pid: i32) -> Option<Owned> {
    // SAFETY: une app disparue rend un objet qui répond par des erreurs.
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null() {
        return None;
    }
    // SAFETY: objet vivant ; une app figée ne doit pas nous figer.
    unsafe { AXUIElementSetMessagingTimeout(app, 1.0) };
    Some(Owned(app))
}

fn window(pid: i32) -> Option<Owned> {
    let app = application(pid)?;
    get(&app, "AXFocusedWindow").or_else(|| get(&app, "AXMainWindow"))
}

/// Ce sur quoi on clique, du plus au moins probable. Le texte simple en dernier.
fn rank(role: &str) -> Option<u32> {
    Some(match role {
        "AXButton" | "AXLink" | "AXMenuItem" | "AXMenuBarItem" | "AXPopUpButton" | "AXMenuButton" | "AXCheckBox" | "AXRadioButton" => 0,
        "AXTextField" | "AXTextArea" | "AXComboBox" | "AXDisclosureTriangle" | "AXSwitch" => 1,
        "AXCell" | "AXRow" | "AXImage" => 2,
        "AXStaticText" | "AXHeading" => 3,
        _ => return None,
    })
}

struct Found {
    element: Owned,
    label: String,
    /// Écart avec le nom demandé, puis rang du rôle.
    score: (u32, u32),
}

/// Assez pour une page web chargée, borné pour que l'ordre reste vif.
const MOST: usize = 6000;
const LONGEST: Duration = Duration::from_millis(2500);

fn search(roots: Vec<Owned>, name: &str) -> Option<Found> {
    let end = Instant::now() + LONGEST;
    let mut queue: std::collections::VecDeque<Owned> = roots.into();
    let mut best: Option<Found> = None;
    let mut seen = 0;
    while let Some(e) = queue.pop_front() {
        seen += 1;
        if seen > MOST || Instant::now() > end {
            break;
        }
        let role = words(&e, "AXRole").unwrap_or_default();
        // Un tableau de mille lignes n'en montre qu'une page.
        let shown = list(&e, "AXVisibleRows");
        queue.extend(if shown.is_empty() { list(&e, "AXChildren") } else { shown });
        let Some(rank) = rank(&role) else { continue };
        // La valeur d'un champ est ce qu'on y a écrit, pas son nom.
        let names: &[&str] = if rank == 3 { &["AXValue", "AXTitle"] } else { &["AXTitle", "AXDescription", "AXPlaceholderValue", "AXHelp"] };
        for label in names.iter().filter_map(|n| words(&e, n)) {
            let Some(gap) = closeness(name, &label) else { continue };
            let score = (gap, rank);
            if best.as_ref().is_none_or(|b| score < b.score) {
                // SAFETY: l'élément est vivant ; on en garde une référence.
                let element = Owned(unsafe { CFRetain(e.0) });
                best = Some(Found { element, label, score });
            }
        }
        if best.as_ref().is_some_and(|b| b.score == (0, 0)) {
            break;
        }
    }
    best
}

/// Clique sur ce qui porte ce nom dans l'app `pid`. Rend le nom trouvé.
pub fn click_in(pid: i32, name: &str) -> Result<String, String> {
    let missing = || format!("Je ne vois pas « {name} » à l'écran");
    let app = application(pid).ok_or_else(missing)?;
    let look = || {
        // Un menu ouvert ou une feuille d'abord, puis la fenêtre, puis les menus.
        let window: Vec<Owned> = window(pid).into_iter().collect();
        search(window, name).or_else(|| search(get(&app, "AXMenuBar").into_iter().collect(), name))
    };
    let found = look().or_else(|| {
        // Chrome et les apps web ne décrivent leur page que si on le demande.
        let asked = [turn_on(&app, "AXManualAccessibility"), turn_on(&app, "AXEnhancedUserInterface")];
        asked.contains(&true).then(|| std::thread::sleep(Duration::from_millis(700)))?;
        look()
    });
    let found = found.ok_or_else(missing)?;
    if found.score.0 > 0 && crate::command::risky(&found.label) {
        return Err(format!("Dis « clique sur {} » en entier pour confirmer", found.label));
    }
    activate(&found.element, found.score.1 == 1).map_err(|_| missing())?;
    Ok(found.label)
}

/// Prend le curseur dans un champ, appuie sur le reste ; à défaut, clique au
/// milieu.
fn activate(e: &Owned, field: bool) -> Result<(), String> {
    if field && turn_on(e, "AXFocused") || act(e, "AXPress") {
        return Ok(());
    }
    let r = frame(e).filter(|r| r.w > 0.0 && r.h > 0.0).ok_or("Cet élément n'est plus à l'écran")?;
    click_at(Point { x: r.x + r.w / 2.0, y: r.y + r.h / 2.0 })
}

fn click_at(at: Point) -> Result<(), String> {
    // Aller, bouton gauche enfoncé, relâché.
    for kind in [5, 1, 2] {
        // SAFETY: l'événement est créé, envoyé et relâché ici.
        unsafe {
            let e = CGEventCreateMouseEvent(std::ptr::null_mut(), kind, at, 0);
            if e.is_null() {
                return Err("macOS a refusé le clic".into());
            }
            CGEventSetFlags(e, 0);
            CGEventPost(0, e);
            CFRelease(e);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

pub fn click(name: &str) -> Result<String, String> {
    click_in(front().ok_or("Aucune app devant")?.0, name)
}

// ---- Tout l'écran, pour qui pilote ----

/// Un élément sur lequel agir. Il garde la main sur le vrai, dans l'app.
pub struct Item {
    element: Owned,
    pub kind: &'static str,
    pub label: String,
    pub value: String,
}

pub struct Seen {
    pub app: String,
    pub title: String,
    pub items: Vec<Item>,
    /// La page dans l'ordre de lecture : un élément de `items`, ou du texte.
    pub lines: Vec<Result<usize, String>>,
}

fn kind(role: &str) -> Option<&'static str> {
    Some(match role {
        "AXButton" | "AXDisclosureTriangle" => "bouton",
        "AXLink" => "lien",
        "AXMenuItem" | "AXMenuButton" | "AXPopUpButton" => "menu",
        "AXCheckBox" | "AXSwitch" => "case",
        "AXRadioButton" => "choix",
        "AXTextField" | "AXTextArea" | "AXComboBox" => "champ",
        "AXRow" | "AXCell" => "ligne",
        _ => return None,
    })
}

const READ: [&str; 11] =
    ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPlaceholderValue", "AXPosition", "AXSize", "AXVisibleRows", "AXChildren", "AXHelp"];
/// Au-delà, un petit modèle se perd et devient lent.
const MOST_ITEMS: usize = 130;

fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most { text } else { text.chars().take(most).chain(['…']).collect() }
}

/// Lit la fenêtre devant de l'app `pid`.
pub fn read(pid: i32, app: String) -> Result<Seen, String> {
    let mut seen = Seen { app, title: String::new(), items: Vec::new(), lines: Vec::new() };
    let Some(of) = application(pid) else { return Ok(seen) };
    let window = window(pid);
    let Some(window) = window else { return Ok(seen) };
    seen.title = words(&window, "AXTitle").unwrap_or_default();
    walk(&window, &mut seen);
    if seen.lines.len() < 8 {
        // Une page web vide n'est souvent qu'une page qui ne se décrit pas encore.
        let asked = [turn_on(&of, "AXManualAccessibility"), turn_on(&of, "AXEnhancedUserInterface")];
        if asked.contains(&true) {
            std::thread::sleep(Duration::from_millis(700));
            seen.items.clear();
            seen.lines.clear();
            walk(&window, &mut seen);
        }
    }
    Ok(seen)
}

fn walk(window: &Owned, seen: &mut Seen) {
    let names: Vec<Owned> = READ.iter().filter_map(|n| cf(n)).collect();
    let refs: Vec<Ref> = names.iter().map(|n| n.0).collect();
    // SAFETY: liste de chaînes vivantes, que le système retient.
    let names_list = unsafe { CFArrayCreate(std::ptr::null(), refs.as_ptr(), refs.len() as isize, &raw const kCFTypeArrayCallBacks) };
    if names_list.is_null() {
        return;
    }
    let names_list = Owned(names_list);
    let bounds = frame(window);
    let end = Instant::now() + LONGEST;
    // L'élément sans nom qui prendra le texte trouvé dedans.
    // SAFETY: la fenêtre est vivante ; on en garde une référence.
    let mut stack: Vec<(Owned, Option<usize>)> = vec![(Owned(unsafe { CFRetain(window.0) }), None)];
    let mut read = 0;
    while let Some((e, owner)) = stack.pop() {
        read += 1;
        if read > MOST || seen.lines.len() >= MOST_ITEMS || Instant::now() > end {
            seen.lines.push(Err("(la suite n'est pas montrée : fais défiler)".into()));
            break;
        }
        let mut out: Ref = std::ptr::null();
        // SAFETY: objets vivants ; la liste rendue nous appartient.
        let r = unsafe { AXUIElementCopyMultipleAttributeValues(e.0, names_list.0, 0, &raw mut out) };
        if r != 0 || out.is_null() {
            continue;
        }
        let v = items_of(&Owned(out));
        if v.len() != READ.len() {
            continue;
        }
        let frame = frame_of(&v[6], &v[7]);
        if let (Some(f), Some(b)) = (frame, bounds) {
            // Hors de la fenêtre : défilé ailleurs, donc pas à l'écran.
            if f.w > 0.0 && f.h > 0.0 && (f.x >= b.x + b.w || f.y >= b.y + b.h || f.x + f.w <= b.x || f.y + f.h <= b.y) {
                continue;
            }
        }
        let role = text_of(&v[0]).unwrap_or_default();
        let secret = text_of(&v[1]).is_some_and(|s| s == "AXSecureTextField");
        let field = kind(&role) == Some("champ");
        let value = if secret { String::new() } else { cut(&text_of(&v[4]).unwrap_or_default(), if field { 300 } else { 200 }) };
        let label = [2, 3, 5, 10].iter().find_map(|&i| text_of(&v[i])).map(|l| cut(&l, 120)).unwrap_or_default();
        let mut owner = owner;
        if let Some(kind) = kind(&role).filter(|k| *k != "ligne" || owner.is_none()) {
            let kind = if secret { "mot de passe" } else { kind };
            seen.lines.push(Ok(seen.items.len()));
            if label.is_empty() || kind == "ligne" {
                owner = Some(seen.items.len());
            }
            let value = if field { value } else { String::new() };
            // SAFETY: élément vivant ; on en garde une référence.
            seen.items.push(Item { element: Owned(unsafe { CFRetain(e.0) }), kind, label, value });
        } else if matches!(role.as_str(), "AXStaticText" | "AXHeading") {
            let words = if value.is_empty() { label } else { value };
            match owner.and_then(|o| seen.items.get_mut(o)) {
                _ if words.is_empty() => {}
                Some(item) if item.label.contains(&words) => {}
                Some(item) if item.label.chars().count() < 160 => {
                    if !item.label.is_empty() {
                        item.label.push_str(", ");
                    }
                    item.label.push_str(&words);
                }
                Some(_) => {}
                None if seen.lines.last().is_some_and(|l| l.as_ref().is_err_and(|t| *t == words)) => {}
                None => seen.lines.push(Err(words)),
            }
            if role == "AXStaticText" {
                continue;
            }
        }
        if field {
            continue;
        }
        let rows = items_of(&v[8]);
        let inside = if rows.is_empty() { items_of(&v[9]) } else { rows };
        stack.extend(inside.into_iter().rev().map(|c| (c, owner)));
    }
    // Un bouton sans nom ne dit pas ce qu'il fait : on ne le propose pas.
    let named: Vec<bool> = seen.items.iter().map(|i| !i.label.is_empty() || i.kind == "champ").collect();
    seen.lines.retain(|l| l.as_ref().map_or(true, |&i| named[i]));
}

impl Item {
    /// Son milieu, en points depuis le coin de l'écran principal.
    pub fn middle(&self) -> Option<(f64, f64)> {
        frame(&self.element).filter(|r| r.w > 0.0 && r.h > 0.0).map(|r| (r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    pub fn click(&self) -> Result<(), String> {
        activate(&self.element, self.kind == "champ")
    }
}

/// Le champ où se trouve le curseur : son nom, et s'il sert à chercher.
pub fn focused() -> Option<(String, bool)> {
    let app = application(front()?.0)?;
    let e = get(&app, "AXFocusedUIElement")?;
    if kind(&words(&e, "AXRole")?) != Some("champ") || words(&e, "AXSubrole").is_some_and(|s| s == "AXSecureTextField") {
        return None;
    }
    let search = words(&e, "AXSubrole").is_some_and(|s| s == "AXSearchField");
    let name = ["AXTitle", "AXDescription", "AXPlaceholderValue"].iter().find_map(|n| words(&e, n)).unwrap_or_default();
    Some((name, search))
}

// ---- Clavier ----

/// La touche qui donne cette lettre sur le clavier de la personne : A n'est pas
/// au même endroit en AZERTY. macOS ne sait le dire que sur le fil principal ;
/// s'il est occupé, on renonce au lieu d'attendre.
fn key_for(letter: char) -> Option<u16> {
    type Ask = (char, std::sync::mpsc::Sender<Option<u16>>);
    extern "C" fn on_main(ask: *mut c_void) {
        // SAFETY: la boîte créée juste en dessous, reprise une seule fois.
        let (letter, answer) = *unsafe { Box::from_raw(ask.cast::<Ask>()) };
        let _ = answer.send(find_key(letter));
    }
    // SAFETY: simple question au système.
    if unsafe { libc::pthread_main_np() } == 1 {
        return find_key(letter);
    }
    let (send, answer) = std::sync::mpsc::channel();
    let ask: *mut Ask = Box::into_raw(Box::new((letter, send)));
    // SAFETY: la file principale vit autant que l'app ; `ask` lui est confié.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, ask.cast(), on_main) };
    answer.recv_timeout(Duration::from_secs(1)).ok().flatten()
}

fn find_key(letter: char) -> Option<u16> {
    (0..50).find(|&key| {
        let (mut out, mut len) = ([0u16; 4], 0usize);
        // SAFETY: événement créé, lu et relâché ici ; tampon de quatre unités.
        unsafe {
            let e = CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, true);
            if e.is_null() {
                return false;
            }
            CGEventSetFlags(e, 0);
            CGEventKeyboardGetUnicodeString(e, out.len(), &raw mut len, out.as_mut_ptr());
            CFRelease(e);
        }
        len == 1 && char::from_u32(u32::from(out[0])) == Some(letter)
    })
}

fn tap(key: u16, flags: u64) -> Result<(), String> {
    post(key, true, flags, &[])?;
    std::thread::sleep(Duration::from_millis(20));
    post(key, false, flags, &[])
}

pub fn press(key: Key) -> Result<(), String> {
    let code = match key {
        Key::Enter => 36,
        Key::Escape => 53,
        Key::Tab => 48,
        Key::Space => 49,
        Key::Delete => 51,
        Key::Left => 123,
        Key::Right => 124,
        Key::Down => 125,
        Key::Up => 126,
        Key::PageUp => 116,
        Key::PageDown => 121,
        Key::Top => 115,
        Key::Bottom => 119,
    };
    tap(code, 0)
}

pub fn shortcut(what: Shortcut) -> Result<(), String> {
    let (letter, flags) = match what {
        Shortcut::NextTab => return tap(48, CONTROL),
        Shortcut::PreviousTab => return tap(48, CONTROL | SHIFT),
        Shortcut::CloseWindow => {
            let w = front().and_then(|(pid, _)| window(pid)).ok_or("Aucune fenêtre devant")?;
            let button = get(&w, "AXCloseButton").ok_or("Cette fenêtre ne se ferme pas")?;
            return act(&button, "AXPress").then_some(()).ok_or_else(|| "Cette fenêtre ne se ferme pas".into());
        }
        Shortcut::Copy => ('c', COMMAND),
        Shortcut::Paste => ('v', COMMAND),
        Shortcut::Undo => ('z', COMMAND),
        Shortcut::Redo => ('z', COMMAND | SHIFT),
        Shortcut::Save => ('s', COMMAND),
        Shortcut::SelectAll => ('a', COMMAND),
        Shortcut::Find => ('f', COMMAND),
        Shortcut::Reload => ('r', COMMAND),
        Shortcut::NewTab => ('t', COMMAND),
        Shortcut::CloseTab => ('w', COMMAND),
        Shortcut::NewWindow => ('n', COMMAND),
        Shortcut::Minimize => ('m', COMMAND),
    };
    tap(key_for(letter).ok_or("Cette touche n'existe pas sur ton clavier")?, flags)
}

// ---- Le reste du Mac ----

pub fn volume(change: i32) -> Result<(), String> {
    let script = match change {
        0 => "set volume output muted true".to_string(),
        n => format!("set volume output volume ((output volume of (get volume settings)) + ({n})) without output muted"),
    };
    let done = Command::new("osascript").args(["-e", &script]).output().map_err(|e| e.to_string())?;
    done.status.success().then_some(()).ok_or_else(|| "Le volume n'a pas changé".into())
}

pub fn browse(url: &str) -> Result<(), String> {
    let done = Command::new("open").arg(url).status().map_err(|e| e.to_string())?;
    done.success().then_some(()).ok_or_else(|| "Le navigateur ne s'est pas ouvert".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_in_front_is_readable() {
        assert!(front().is_none_or(|(pid, _)| pid > 0));
    }
}
