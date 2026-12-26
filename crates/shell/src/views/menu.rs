//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::folders;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;
use std::rc::Rc;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn to_folder(id: &str, to: Option<String>) -> Act {
    let id = id.to_string();
    Act::Set(Rc::new(move |c| folders::put(&mut c.search.folders, &id, to.as_deref())))
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if st.cfg.search.all_apps && st.app(id).is_some() {
                let all = &st.cfg.search.folders;
                let now = folders::of(all, id);
                // With no other folder to choose there is nothing to ask.
                let choice = all.len() > now.is_some() as usize;
                v.push(if choice { i(g::FOLDER, tr("Move to a folder…"), Act::Open(What::Menu(Menu::ToFolder(id.clone())))) } else { i(g::FOLDER, tr("New folder"), Act::FolderNew(id.clone())) });
                if now.is_some() {
                    v.push(i(g::CLOSE, tr("Take out of the folder"), to_folder(id, None)));
                }
            }
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::ToFolder(id) => {
            let now = folders::of(&st.cfg.search.folders, id);
            let mut v: Vec<_> = st.cfg.search.folders.iter().filter(|f| Some(*f) != now).map(|f| i(g::FOLDER, &f.name, to_folder(id, Some(f.name.clone())))).collect();
            v.extend([None, i(g::ADD, tr("New folder"), Act::FolderNew(id.clone()))]);
            v
        }
        Menu::Folder(name) => {
            let gone = name.clone();
            vec![
                i(g::FOLDER, tr("Open"), Act::Folder(Some(name.clone()))),
                i(g::EDIT, tr("Rename"), Act::FolderName(name.clone())),
                None,
                i(g::CLOSE, tr("Remove the folder, keep the apps"), Act::Set(Rc::new(move |c| c.search.folders.retain(|f| f.name != gone)))),
            ]
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))];
            // The search finds files that are on no list.
            if st.cfg.search.recent && st.recent.iter().any(|r| r.1.eq_ignore_ascii_case(path)) {
                v.extend([None, i(g::CLOSE, tr("Remove from the list"), Act::Unlist(path.clone()))]);
            }
            v
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid, key) => {
            let mut rows = vec![];
            if super::quick::pins_count(st) {
                let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
                rows.push(i(glyph, label, super::quick::toggle_pin(key.clone())));
            }
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![i(g::PASTE, tr("Paste"), Act::Paste(*id)), i(g::COPY, tr("Copy"), Act::StashCopy(*id))];
            // What is on the shelf stays anyway.
            if !x.shelf {
                v.push(i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)));
            }
            v.push(None);
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(if x.shelf { i(g::CLOSE, tr("Take off the shelf"), Act::StashDelete(*id)) } else { bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)) });
            v
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        ui.p.icon(i.glyph, q.cut_left(16.0), 14.0, if i.bad { c.bad } else { c.dim });
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_app_can_be_put_into_a_folder_and_out_of_it() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Chess", "Go"].map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.into(), ..Default::default() }).to_vec();
        let says = |st: &State, m: Menu| items(st, 0, &m).into_iter().flatten().map(|i| i.label).collect::<Vec<_>>();
        let choose = |st: &mut State, m: Menu, label: &str| match items(st, 0, &m).into_iter().flatten().find(|i| i.label == label).map(|i| i.act) {
            Some(Act::Set(f)) => f(&mut st.cfg),
            _ => panic!("{label}"),
        };
        let has = |st: &State, l: &str| says(st, Menu::StartApp("go".into())).iter().any(|x| x == l);
        assert!(has(&st, "New folder") && !has(&st, "Move to a folder…") && !has(&st, "Take out of the folder"));
        folders::put(&mut st.cfg.search.folders, "chess", Some("Games"));
        assert!(has(&st, "Move to a folder…") && !has(&st, "New folder"));
        choose(&mut st, Menu::ToFolder("go".into()), "Games");
        assert_eq!(st.cfg.search.folders[0].apps, ["chess", "go"]);
        // It is not offered the folder it is in.
        assert_eq!(says(&st, Menu::ToFolder("go".into())), ["New folder"]);
        assert!(has(&st, "New folder") && has(&st, "Take out of the folder"));
        choose(&mut st, Menu::StartApp("go".into()), "Take out of the folder");
        assert_eq!(st.cfg.search.folders[0].apps, ["chess"]);
        choose(&mut st, Menu::Folder("Games".into()), "Remove the folder, keep the apps");
        assert!(st.cfg.search.folders.is_empty() && st.apps.len() == 2);
        // Without the list there is nothing to sort.
        st.cfg.search.all_apps = false;
        assert!(!has(&st, "New folder"));
    }
    #[test]
    fn only_what_is_on_the_list_can_be_taken_off_it() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        st.recent = vec![("Plan.txt".into(), r"C:\Notes\Plan.txt".into())];
        let off = |st: &State, p: &str| items(st, 0, &Menu::File(p.into())).into_iter().flatten().any(|i| matches!(i.act, Act::Unlist(q) if q == p));
        assert!(off(&st, r"C:\Notes\Plan.txt") && !off(&st, r"C:\Notes\Other.txt"));
        st.cfg.search.recent = false;
        assert!(!off(&st, r"C:\Notes\Plan.txt"));
    }
}
