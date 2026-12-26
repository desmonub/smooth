//! Notification-area icons. Programs send them to whatever window is called `Shell_TrayWnd`;
//! this one stands in front of Explorer's, keeps a copy, and passes every message on.
use crate::image::{self, Pixels};
use crate::util::{hwnd, id, text};
use crate::Post;
use smooth_core::tray_memory::{Key, Known, Memory};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icon {
    pub hwnd: isize,
    pub uid: u32,
    guid: u128,
    /// Window handles, list positions and tooltips can all change during a session.
    pub pin_key: String,
    pub tip: String,
    pub image: Option<std::sync::Arc<Pixels>>,
    pub hidden: bool,
    callback: u32,
    version: u32,
}

impl Icon {
    /// One that belongs to nobody, for pictures and tests.
    pub fn made_up(tip: &str, image: Pixels) -> Icon {
        Icon { tip: tip.into(), pin_key: tip.into(), image: Some(image.into()), ..Default::default() }
    }
    /// Whether there is something of it to show.
    pub fn available(&self) -> bool {
        !self.hidden && !self.of_windows() && self.image.is_some()
    }

    /// Volume, network, battery and notifications, which Windows itself puts there.
    pub fn of_windows(&self) -> bool {
        (0x7820_AE73..=0x7820_AE76).contains(&(self.guid as u32))
    }
}

fn guid_key(guid: u128) -> String {
    format!("guid:{guid:032x}")
}
fn app_key(exe: &str, uid: u32) -> String {
    format!("app:{}:{uid}", crate::util::file_stem(exe).to_lowercase())
}
fn pin_key(r: &Request, by_guid: bool) -> String {
    if by_guid {
        return guid_key(r.guid);
    }
    let h = hwnd(r.hwnd);
    if let Some(path) = crate::util::process_path(crate::wins::pid(h)) {
        return app_key(&path, r.uid);
    }
    // A higher-integrity process may not allow a query for its executable.
    let mut name = [0u16; 256];
    let len = unsafe { GetClassNameW(h, &mut name) };
    format!("class:{}:{}", String::from_utf16_lossy(&name[..len as usize]), r.uid)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Icons(Vec<Icon>),
    /// An old-style balloon: icon owner, title, text.
    Balloon {
        hwnd: isize,
        title: String,
        body: String,
    },
}

/// One request to add, change or remove an icon, as it travels between processes.
#[derive(Debug, PartialEq)]
struct Request {
    what: u32,
    hwnd: isize,
    uid: u32,
    flags: u32,
    callback: u32,
    hicon: isize,
    tip: String,
    state: u32,
    mask: u32,
    info: String,
    version: u32,
    title: String,
    guid: u128,
}
fn parse(b: &[u8]) -> Option<Request> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let s = |at: usize, n: usize| b.get(at..at + n * 2).map(|x| text(&x.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())).unwrap_or_default();
    if u(0)? != 0x3475_3423 {
        return None;
    }
    const N: usize = 8;
    Some(Request {
        what: u(4)?,
        // Handles travel as 32 bits and are sign-extended.
        hwnd: u(N + 4)? as i32 as isize,
        uid: u(N + 8)?,
        flags: u(N + 12)?,
        callback: u(N + 16)?,
        hicon: u(N + 20)? as i32 as isize,
        tip: s(N + 24, 128),
        state: u(N + 280).unwrap_or(0),
        mask: u(N + 284).unwrap_or(0),
        info: s(N + 288, 256),
        version: u(N + 800).unwrap_or(0),
        title: s(N + 804, 64),
        guid: b.get(N + 936..N + 952).map_or(0, |x| u128::from_le_bytes(x.try_into().unwrap())),
    })
}

const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SETVERSION: u32 = 4;
/// Our own: a change that is as good as a new icon if there is none yet.
const CHANGE_OR_ADD: u32 = 100;

/// Apply a request. Returns whether the list changed, or `None` if there was no such icon.
fn apply(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>) -> Option<bool> {
    let by_guid = r.flags & NIF_GUID.0 != 0 && r.guid != 0;
    let at = list.iter().position(|i| if by_guid { i.guid == r.guid } else { i.hwnd == r.hwnd && i.uid == r.uid });
    match r.what {
        DELETE => at.map(|i| {
            list.remove(i);
            true
        }),
        SETVERSION => at.map(|i| {
            list[i].version = r.version;
            false
        }),
        ADD | MODIFY | CHANGE_OR_ADD => {
            if r.what == MODIFY && at.is_none() {
                return None;
            }
            let i = at.unwrap_or_else(|| {
                list.push(Icon { hwnd: r.hwnd, uid: r.uid, guid: if by_guid { r.guid } else { 0 }, pin_key: pin_key(r, by_guid), ..Default::default() });
                list.len() - 1
            });
            let before = list[i].clone();
            let o = &mut list[i];
            // A program that names its icon by GUID may leave its window out of later requests.
            // Keep the one we know, or the icon is taken for dead and removed.
            if r.hwnd != 0 {
                (o.hwnd, o.uid) = (r.hwnd, r.uid);
            }
            if r.flags & NIF_MESSAGE.0 != 0 {
                o.callback = r.callback;
            }
            if r.flags & NIF_TIP.0 != 0 {
                o.tip = r.tip.clone();
            }
            if r.flags & NIF_ICON.0 != 0 {
                if let Some(p) = image(r.hicon) {
                    if o.image.as_deref() != Some(&p) {
                        o.image = Some(p.into());
                    }
                }
            }
            if r.flags & NIF_STATE.0 != 0 && r.mask & NIS_HIDDEN.0 != 0 {
                o.hidden = r.state & NIS_HIDDEN.0 != 0;
            }
            Some(before != list[i] || at.is_none())
        }
        _ => Some(false),
    }
}

/// Somebody asks where an icon is (1) or how large (2), and whose it is.
#[derive(Debug, PartialEq)]
struct Question {
    part: u32,
    hwnd: isize,
    uid: u32,
    guid: u128,
}
fn question(b: &[u8]) -> Option<Question> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let guid = u128::from_le_bytes(b.get(24..40)?.try_into().unwrap());
    (u(0)? == 0x3475_3423).then_some(Question { part: u(4)?, hwnd: u(16)? as i32 as isize, uid: u(20)?, guid })
}
/// Where an icon is: left, top, right and bottom on the screen.
#[derive(Clone, Copy)]
struct Place {
    hwnd: isize,
    uid: u32,
    guid: u128,
    at: [i32; 4],
}
/// Of the icon that was clicked last. Explorer only knows about its own taskbar, which is hidden, and
/// menus would open in a corner of the screen.
static PLACE: Mutex<Option<Place>> = Mutex::new(None);

fn answer(q: &Question, p: &Place) -> Option<LRESULT> {
    let [left, top, right, bottom] = p.at;
    if !(q.guid != 0 && q.guid == p.guid || q.hwnd == p.hwnd && q.uid == p.uid) {
        return None;
    }
    let pair = |x: i32, y: i32| LRESULT(((y as u16 as u32) << 16 | x as u16 as u32) as isize);
    match q.part {
        1 => Some(pair(left, top)),
        2 => Some(pair(right - left, bottom - top)),
        _ => None,
    }
}

struct Host {
    icons: Vec<Icon>,
    post: Post<Event>,
    memory: Memory,
    /// Not everything in it is in the file.
    news: bool,
    /// How often the timer has come, and when that began.
    ticks: u32,
    since: i64,
    /// Icons that were taken away: from which window, and at which tick.
    taken: Vec<(isize, Key, u32)>,
}
/// By this tick every program that answers has done so.
const ANSWERED: u32 = 3;

fn file() -> PathBuf {
    crate::util::data_dir().join("tray.json")
}
fn key(i: &Icon) -> Option<Key> {
    let exe = crate::util::process_path(owner_pid(i))?;
    Some(Key { exe, uid: if i.guid == 0 { i.uid } else { 0 }, guid: i.guid })
}
fn class(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
/// The window of this kind that belongs to this program, wherever it is.
fn window(class_name: &str, exe: &str) -> Option<HWND> {
    let name = HSTRING::from(class_name);
    // Some only wait for messages, and are not among the others.
    [None, Some(HWND_MESSAGE)].into_iter().find_map(|parent| {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(parent, after, &name, None) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if crate::util::process_path(pid).is_some_and(|p| p.eq_ignore_ascii_case(exe)) {
                return Some(h);
            }
            after = Some(h);
        }
        None
    })
}
impl Host {
    fn learn(&mut self, r: &Request) {
        let by_guid = r.flags & NIF_GUID.0 != 0 && r.guid != 0;
        let Some(i) = self.icons.iter().find(|i| if by_guid { i.guid == r.guid } else { i.hwnd == r.hwnd && i.uid == r.uid }) else { return };
        let (Some(p), Some(key)) = (i.image.as_ref().filter(|_| !i.hidden && !i.of_windows()), key(i)) else { return };
        // One that has been running for a while sent it because it was asked.
        let answers = r.what == ADD && self.ticks < ANSWERED && crate::util::process_since(owner_pid(i)).is_some_and(|t| t + 20 < self.since);
        let known = Known { key, class: class(hwnd(i.hwnd)), callback: i.callback, version: i.version, tip: i.tip.clone(), size: (p.w, p.h), picture: p.bgra.clone(), answers };
        self.news |= self.memory.learn(known);
    }
    fn tick(&mut self) -> bool {
        self.ticks += 1;
        // A program that ends takes its icon along, and will have it again. One that goes on without does not want it.
        let (now, memory, news) = (self.ticks, &mut self.memory, &mut self.news);
        self.taken.retain(|(h, k, at)| {
            if now < at + 2 {
                return true;
            }
            if unsafe { IsWindow(Some(hwnd(*h))) }.as_bool() {
                *news |= memory.forget(k);
            }
            false
        });
        let n = self.icons.len();
        self.icons.retain(|i| unsafe { IsWindow(Some(hwnd(i.hwnd))) }.as_bool());
        let mut changed = n != self.icons.len();
        if self.ticks == ANSWERED {
            let here: Vec<Key> = self.icons.iter().filter_map(key).collect();
            for k in self.memory.silent(&here) {
                let Some(h) = window(&k.class, &k.key.exe) else { continue };
                let image = Pixels { w: k.size.0, h: k.size.1, bgra: k.picture.clone() };
                // The same as when it was sent, so an icon pinned to the bar stays there.
                let pin_key = if k.key.guid != 0 { guid_key(k.key.guid) } else { app_key(&k.key.exe, k.key.uid) };
                self.icons.push(Icon {
                    hwnd: id(h),
                    uid: k.key.uid,
                    guid: k.key.guid,
                    pin_key,
                    tip: k.tip.clone(),
                    image: Some(image.into()),
                    hidden: false,
                    callback: k.callback,
                    version: k.version,
                });
                changed = true;
            }
        }
        if std::mem::take(&mut self.news) {
            self.write();
        }
        changed
    }
    fn write(&mut self) {
        // Programs that were removed, or have moved with an update.
        self.memory.keep(|k| std::path::Path::new(&k.exe).try_exists().unwrap_or(true));
        let (to, new) = (file(), file().with_extension("new"));
        if let Err(e) = std::fs::write(&new, self.memory.write()).and_then(|_| std::fs::rename(&new, &to)) {
            eprintln!("cannot remember the background icons: {e}");
        }
    }
}
thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });
static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn explorer() -> Option<HWND> {
    crate::taskbar::explorer_bars().into_iter().next()
}
fn forward(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(h) = explorer() else { return LRESULT(0) };
    let mut out = 0usize;
    unsafe {
        SendMessageTimeoutW(h, m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out));
    }
    LRESULT(out as isize)
}

/// Programs look on the first taskbar for the window that keeps the list of tasks. Without it `ITaskbarList` refuses to
/// work at all, which some programs do not survive. Explorer still has one, and a new one whenever it starts again.
unsafe fn lend_tasks(h: HWND) {
    const NAME: PCWSTR = w!("TaskbandHWND");
    unsafe {
        let real = explorer().map(|e| GetPropW(e, NAME)).unwrap_or_default();
        if real == GetPropW(h, NAME) {
            return;
        }
        let _ = if real.is_invalid() { RemovePropW(h, NAME).map(|_| ()) } else { SetPropW(h, NAME, Some(real)) };
    }
}

const RAISE: usize = 1;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COPYDATA => {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == 3 && !c.lpData.is_null() {
                    let q = question(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize));
                    let place = *PLACE.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(a) = q.zip(place).and_then(|(q, p)| answer(&q, &p)) {
                        return a;
                    }
                }
                let through = forward(m, w, l);
                if c.dwData != 1 || c.lpData.is_null() {
                    return through;
                }
                let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                let Some(mut r) = parse(bytes) else { return through };
                // Explorer knows an icon we have never seen, and this says all there is to know about it.
                let whole = NIF_MESSAGE.0 | NIF_ICON.0;
                if r.what == MODIFY && through.0 != 0 && r.flags & whole == whole {
                    r.what = CHANGE_OR_ADD;
                }
                let mut ok = through;
                let mut events = vec![];
                HOST.with_borrow_mut(|host| {
                    let Some(host) = host else { return };
                    if r.what == DELETE {
                        let by_guid = r.flags & NIF_GUID.0 != 0 && r.guid != 0;
                        let i = host.icons.iter().find(|i| if by_guid { i.guid == r.guid } else { i.hwnd == r.hwnd && i.uid == r.uid });
                        host.taken.extend(i.and_then(|i| Some((i.hwnd, key(i)?, host.ticks))));
                    }
                    match apply(&mut host.icons, &r, |i| image::from_hicon(HICON(i as _))) {
                        Some(changed) => {
                            ok = LRESULT(1);
                            if changed || r.what == SETVERSION {
                                host.learn(&r);
                            }
                            if changed {
                                events.push((host.post.clone(), Event::Icons(host.icons.clone())));
                            }
                        }
                        None => ok = LRESULT(0),
                    }
                    if matches!(r.what, ADD | MODIFY | CHANGE_OR_ADD) && r.flags & NIF_INFO.0 != 0 && !r.info.is_empty() {
                        events.push((host.post.clone(), Event::Balloon { hwnd: r.hwnd, title: r.title.clone(), body: r.info.clone() }));
                    }
                });
                for (p, e) in events {
                    p(e);
                }
                ok
            }
            WM_TIMER => {
                lend_tasks(h);
                // Explorer raises its own window now and then; whoever is in front gets the icons.
                if FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|f| f != h) {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                let other = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    host.tick().then(|| (host.post.clone(), host.icons.clone()))
                });
                if let Some((p, i)) = other {
                    p(Event::Icons(i));
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = RemovePropW(h, w!("TaskbandHWND"));
                HOST.with_borrow_mut(|host| host.iter_mut().for_each(Host::write));
                PostQuitMessage(0);
                LRESULT(0)
            }
            // Everything else that programs ask of the taskbar goes to the real one.
            _ if m >= WM_USER => forward(m, w, l),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// Start collecting icons. Programs are asked to send theirs again.
pub fn start(post: Post<Event>) {
    if WINDOW.load(Relaxed) != 0 {
        return;
    }
    crate::util::thread("tray", move || unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        let memory = Memory::read(&std::fs::read_to_string(file()).unwrap_or_default());
        HOST.set(Some(Host { icons: vec![], post, memory, news: false, ticks: 0, since: crate::util::now(), taken: vec![] }));
        let Ok(h) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
        // Programs look for the notification area inside.
        let _ = CreateWindowExW(Default::default(), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(hi.into()), None);
        // Programs running as administrator are allowed to talk to us, and so are the ones below.
        let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
        lend_tasks(h);
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        WINDOW.store(id(h), Relaxed);
        SetTimer(Some(h), RAISE, 2000, None);
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        WINDOW.store(0, Relaxed);
        let _ = UnregisterClassW(w!("Shell_TrayWnd"), Some(hi.into()));
    });
}
pub fn stop() {
    let h = WINDOW.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        for _ in 0..100 {
            if WINDOW.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Left,
    /// The second click; the first was already sent.
    Double,
    Right,
    Middle,
}

/// Where our taskbar window has to be for an icon that was clicked, as left, top, width and height. Nobody sees it, but some programs
/// measure it and open their menu above it, against its right end. Logitech G HUB does so only if it starts at 0, the edge of the
/// main screen, whichever screen the icon is on.
fn beside([_, top, right, bottom]: [i32; 4]) -> Option<[i32; 4]> {
    (top > 0 && right > 0 && bottom > top).then_some([0, top, right, bottom - top])
}

/// Tell the icon's owner it was clicked at a point on screen. `place`: where the icon is, as left,
/// top, right and bottom, for those that ask.
pub fn click(i: &Icon, c: Click, x: i32, y: i32, place: [i32; 4]) {
    *PLACE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Place { hwnd: i.hwnd, uid: i.uid, guid: i.guid, at: place });
    unsafe {
        if i.callback == 0 || !IsWindow(Some(hwnd(i.hwnd))).as_bool() {
            return;
        }
        let bar = WINDOW.load(Relaxed);
        if let Some([x, y, w, h]) = beside(place).filter(|_| bar != 0) {
            // Whoever clicks does not wait for the window, which may be waiting for Explorer.
            let _ = SetWindowPos(hwnd(bar), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd(i.hwnd), Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let modern = i.version >= 4;
        let send = |msg: u32| {
            let (w, l) = if modern { (((y as u16 as usize) << 16) | x as u16 as usize, ((i.uid << 16) | msg) as isize) } else { (i.uid as usize, msg as isize) };
            let _ = SendNotifyMessageW(hwnd(i.hwnd), i.callback, WPARAM(w), LPARAM(l));
        };
        send(WM_MOUSEMOVE);
        match c {
            Click::Left => {
                send(WM_LBUTTONDOWN);
                send(WM_LBUTTONUP);
                if i.version >= 3 {
                    send(NIN_SELECT);
                }
            }
            Click::Double => {
                send(WM_LBUTTONDBLCLK);
                send(WM_LBUTTONUP);
            }
            Click::Right => {
                send(WM_RBUTTONDOWN);
                send(WM_RBUTTONUP);
                if i.version >= 3 {
                    send(WM_CONTEXTMENU);
                }
            }
            Click::Middle => {
                send(WM_MBUTTONDOWN);
                send(WM_MBUTTONUP);
            }
        }
    }
}
pub fn owner_pid(i: &Icon) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd(i.hwnd), Some(&mut pid)) };
    pid
}
pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wire(what: u32, uid: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, 0x3475_3423);
        put(4, what);
        put(8 + 4, 0xFFFF_FF00);
        put(8 + 8, uid);
        put(8 + 12, flags);
        put(8 + 16, 1234);
        for (i, u) in tip.encode_utf16().enumerate() {
            b[8 + 24 + i * 2..][..2].copy_from_slice(&u.to_le_bytes());
        }
        b
    }
    #[test]
    fn life_of_an_icon() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, b: Vec<u8>| apply(l, &parse(&b).unwrap(), |_| None);
        assert_eq!(go(&mut l, wire(MODIFY, 7, 5, "x")), None, "changing an unknown icon fails");
        assert_eq!(go(&mut vec![], wire(CHANGE_OR_ADD, 7, 5, "x")), Some(true), "unless Explorer knows it");
        assert_eq!(go(&mut l, wire(ADD, 7, 5, "Zażółć")), Some(true));
        assert_eq!((l[0].tip.as_str(), l[0].hwnd, l[0].callback), ("Zażółć", -256, 1234));
        assert_eq!(go(&mut l, wire(MODIFY, 7, 4, "Zażółć")), Some(false), "same tip, nothing to redraw");
        assert_eq!(go(&mut l, wire(DELETE, 7, 0, "")), Some(true));
        assert!(l.is_empty());
    }
    /// As Proton VPN does it: the window comes with the icon and is left out afterwards.
    #[test]
    fn an_icon_named_by_guid_keeps_its_window() {
        let named = |what: u32, window: u32, state: u32| {
            let mut b = wire(what, 0, NIF_GUID.0 | NIF_STATE.0, "");
            let mut put = |at: usize, v: u32| b[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
            put(4, window);
            put(280, state);
            put(284, NIS_HIDDEN.0);
            put(936, 0x5048_7227);
            b
        };
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, b: Vec<u8>| apply(l, &parse(&b).unwrap(), |_| None);
        assert_eq!(go(&mut l, named(ADD, 67296, NIS_HIDDEN.0)), Some(true));
        let key = l[0].pin_key.clone();
        assert_eq!(go(&mut l, named(MODIFY, 0, 0)), Some(true), "it comes out of hiding");
        assert_eq!((l.len(), l[0].hwnd, l[0].hidden), (1, 67296, false));
        go(&mut l, named(DELETE, 67296, 0));
        go(&mut l, named(ADD, 72951, 0));
        assert_eq!(l[0].pin_key, key);
    }
    #[test]
    fn an_icon_is_where_it_was_clicked() {
        let ask = |part: u32, hwnd: u32, uid: u32, guid: u128| {
            let mut b: Vec<u8> = [0x3475_3423, part, 40, 0, hwnd, uid].iter().flat_map(|v| v.to_le_bytes()).collect();
            b.extend(guid.to_le_bytes());
            question(&b).unwrap()
        };
        // On a screen to the left of the main one.
        let place = Place { hwnd: -256, uid: 7, guid: 0, at: [-30, 1400, 6, 1440] };
        let pair = |x: i32, y: i32| Some(LRESULT((y << 16 | (x & 0xFFFF)) as isize));
        assert_eq!(answer(&ask(1, 0xFFFF_FF00, 7, 0), &place), pair(-30, 1400));
        assert_eq!(answer(&ask(2, 0xFFFF_FF00, 7, 0), &place), pair(36, 40), "its size, not its other end");
        assert_eq!(answer(&ask(1, 0xFFFF_FF00, 8, 0), &place), None, "another icon of the same window");
        assert_eq!(answer(&ask(3, 0xFFFF_FF00, 7, 0), &place), None);
        assert_eq!(answer(&ask(1, 0, 0, 5), &Place { guid: 5, ..place }), pair(-30, 1400), "by its name");
        assert_eq!(question(&[1; 40]), None);
        assert_eq!(question(&ask_bytes()[..30]), None);
    }
    #[test]
    fn the_taskbar_ends_at_the_icon() {
        assert_eq!(beside([1992, 1389, 2020, 1429]), Some([0, 1389, 2020, 40]));
        assert_eq!(beside([4232, 1392, 4260, 1432]), Some([0, 1392, 4260, 40]), "on the screen to the right");
        assert_eq!(beside([-60, 1392, -32, 1432]), None, "it cannot end before it starts");
        assert_eq!(beside([1992, 0, 2020, 40]), None, "nothing fits above it");
    }
    fn ask_bytes() -> Vec<u8> {
        0x3475_3423u32.to_le_bytes().into_iter().chain([0; 36]).collect()
    }
    #[test]
    fn rubbish_is_refused() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[1; 40]), None);
        assert!(parse(&wire(ADD, 1, 0, "a")[..40]).is_some_and(|r| r.tip.is_empty()));
    }
}
