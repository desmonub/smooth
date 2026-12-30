//! Folders in the list of all apps. An app is in one of them, or in none.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub name: String,
    /// App ids. One that is not installed stays, so that the app is in its place when it comes back.
    pub apps: Vec<String>,
}

/// Names that differ only in capitals mean the same folder.
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
/// The folder an app is in.
pub fn of<'a>(all: &'a [Folder], id: &str) -> Option<&'a Folder> {
    all.iter().find(|f| f.apps.iter().any(|a| a == id))
}
/// Move an app into a folder, which is made if there is none of that name, or out of the one it is in.
pub fn put(all: &mut Vec<Folder>, id: &str, to: Option<&str>) {
    for f in all.iter_mut() {
        f.apps.retain(|a| a != id);
    }
    if let Some(to) = to {
        match all.iter_mut().find(|f| same(&f.name, to)) {
            Some(f) => f.apps.push(id.into()),
            None => all.push(Folder { name: to.into(), apps: vec![id.into()] }),
        }
    }
    tidy(all);
}
/// `false` if another folder has that name already.
pub fn rename(all: &mut [Folder], from: &str, to: &str) -> bool {
    if !same(from, to) && all.iter().any(|f| same(&f.name, to)) {
        return false;
    }
    if let Some(f) = all.iter_mut().find(|f| same(&f.name, from)) {
        f.name = to.into();
    }
    true
}
/// A name nobody has yet: the wanted one, or that with a number.
pub fn unused(all: &[Folder], name: &str) -> String {
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} {n}")));
    names.into_iter().find(|n| !all.iter().any(|f| same(&f.name, n))).unwrap_or_default()
}
/// Folders of the same name are one, an app is only in the first that has it, and nothing is kept without a name or an app.
pub fn tidy(all: &mut Vec<Folder>) {
    let mut seen = HashSet::new();
    let mut out: Vec<Folder> = vec![];
    for f in all.drain(..) {
        let name = f.name.trim();
        if name.is_empty() {
            continue;
        }
        let apps = f.apps.into_iter().filter(|a| seen.insert(a.clone()));
        match out.iter_mut().find(|o| same(&o.name, name)) {
            Some(o) => o.apps.extend(apps),
            None => out.push(Folder { name: name.into(), apps: apps.collect() }),
        }
    }
    out.retain(|f| !f.apps.is_empty());
    *all = out;
}
/// A folder with what is installed of it, in the order of the list.
pub type Full<'a, T> = (&'a Folder, Vec<&'a T>);
/// The folders that have something to show, and the apps that are in none.
pub fn split<'a, T>(all: &'a [Folder], apps: impl IntoIterator<Item = &'a T>, id: impl Fn(&T) -> &str) -> (Vec<Full<'a, T>>, Vec<&'a T>) {
    let place: HashMap<&str, usize> = all.iter().enumerate().flat_map(|(i, f)| f.apps.iter().map(move |a| (a.as_str(), i))).collect();
    let mut full: Vec<Full<T>> = all.iter().map(|f| (f, vec![])).collect();
    let mut loose = vec![];
    for a in apps {
        match place.get(id(a)) {
            Some(i) => full[*i].1.push(a),
            None => loose.push(a),
        }
    }
    full.retain(|f| !f.1.is_empty());
    (full, loose)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(name: &str, apps: &[&str]) -> Folder {
        Folder { name: name.into(), apps: apps.iter().map(|a| a.to_string()).collect() }
    }
    #[test]
    fn an_app_is_in_one_folder() {
        let mut v = vec![f("Games", &["chess"])];
        put(&mut v, "paint", Some("Drawing"));
        put(&mut v, "go", Some("games"));
        assert_eq!(v, [f("Games", &["chess", "go"]), f("Drawing", &["paint"])]);
        put(&mut v, "go", Some("Drawing"));
        assert_eq!(of(&v, "go").map(|f| f.name.as_str()), Some("Drawing"));
        // Again where it is already.
        put(&mut v, "chess", Some("Games"));
        assert_eq!(v, [f("Games", &["chess"]), f("Drawing", &["paint", "go"])]);
        // The last one takes the folder along.
        put(&mut v, "chess", None);
        assert_eq!(v, [f("Drawing", &["paint", "go"])]);
        assert_eq!(of(&v, "chess"), None);
    }
    #[test]
    fn a_name_belongs_to_one_folder() {
        let mut v = vec![f("Games", &["a"]), f("Work", &["b"])];
        assert!(!rename(&mut v, "Work", "GAMES"));
        assert_eq!(v[1].name, "Work");
        // Only its capitals.
        assert!(rename(&mut v, "Work", "WORK") && rename(&mut v, "Games", "Fun"));
        assert_eq!(v, [f("Fun", &["a"]), f("WORK", &["b"])]);
        assert_eq!((unused(&v, "New folder"), unused(&v, "fun")), ("New folder".into(), "fun 2".into()));
        v.push(f("Fun 2", &["c"]));
        assert_eq!(unused(&v, "Fun"), "Fun 3");
    }
    #[test]
    fn what_was_written_by_hand_is_put_right() {
        let mut v = vec![f(" Games ", &["a", "a", "b"]), f("", &["c"]), f("Empty", &[]), f("Work", &["b", "d"]), f("games", &["e"]), f("Twice", &["a"])];
        tidy(&mut v);
        assert_eq!(v, [f("Games", &["a", "b", "e"]), f("Work", &["d"])]);
    }
    #[test]
    fn every_app_is_shown_once() {
        let v = [f("Games", &["go", "gone", "chess"]), f("Old", &["gone too"]), f("Work", &["mail"])];
        let apps = ["chess", "clock", "go", "mail", "paint"];
        let (full, loose) = split(&v, &apps, |a| a);
        let full: Vec<_> = full.into_iter().map(|(f, a)| (f.name.as_str(), a.into_iter().copied().collect::<Vec<_>>())).collect();
        // In the order of the list; what is not installed is left out, and so is a folder with nothing else.
        assert_eq!(full, [("Games", vec!["chess", "go"]), ("Work", vec!["mail"])]);
        assert_eq!(loose, [&"clock", &"paint"]);
        assert_eq!(split(&[], &apps, |a| a).1.len(), 5);
    }
}
