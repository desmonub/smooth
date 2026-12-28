//! Asks Claude Code how much of its limits is used. Its status line, the other way to know, only exists in a terminal: in VS Code
//! and everything made from it there is none. Claude Code signs in by itself; Smooth sees percentages and times.
use smooth_core::usage::{self, Plan, Report};
use smooth_platform::{self as os, util};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

/// `/usage` is answered on this computer's side and costs nothing. Anything else in its place would be a question to the model, so these
/// go to the program as they are, never through a shell. Versions without `--safe-mode` refuse to start with it, before they
/// send anything; it also keeps out hooks, plugins and servers of the user, which have no business here.
const QUESTION: [&str; 9] = ["-p", "/usage", "--output-format", "stream-json", "--verbose", "--safe-mode", "--no-session-persistence", "--tools", ""];
/// The first version with `--safe-mode`. It already answers `/usage` by itself.
const OLDEST: Version = [2, 1, 169];
type Version = [u32; 3];
/// It takes one or two seconds.
const PATIENCE: Duration = Duration::from_secs(30);
/// Seconds between two questions, and the age at which numbers are worth a new one.
const AGAIN: i64 = 600;
/// The same for numbers that only a warning needs. The website and other computers use the limits too, and leave no trace here.
const WATCH: i64 = 1800;

/// How the last question went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    None,
    Limits,
    /// There is no Claude Code on this computer, or only one that is too old.
    Missing,
    Old,
    /// It did not start, or did not answer in time.
    Silent,
    /// An answer without limits in it.
    Nothing,
    /// The question counted towards the limits.
    Spent,
}
/// Who would see new numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Nobody,
    /// They are on the bar, among other things.
    Bar,
    /// Somebody has opened them.
    Panel,
}

struct Memory {
    /// When it was last asked, however that went.
    at: Option<i64>,
    outcome: Outcome,
    plan: Option<Plan>,
}
static MEMORY: Mutex<Memory> = Mutex::new(Memory::NEW);

impl Memory {
    const NEW: Memory = Memory { at: None, outcome: Outcome::None, plan: None };
    /// Whether to ask now. `seen`: how old the newest numbers are, whoever they come from. `warn`: whether the user wants
    /// to hear of a limit that is nearly used up. `used`: whether Claude Code did anything since then.
    fn due(&self, now: i64, seen: Option<i64>, who: Audience, warn: bool, used: impl Fn(i64) -> bool) -> bool {
        let within = |time: i64| [self.at, seen].into_iter().flatten().any(|t| (0..time).contains(&(now - t)));
        if self.outcome == Outcome::Spent || within(AGAIN) {
            return false;
        }
        match who {
            Audience::Nobody => false,
            Audience::Bar => warn && !within(WATCH) || used(self.at.unwrap_or(0)),
            Audience::Panel => true,
        }
    }
    fn heard(&mut self, answer: Result<Report, Outcome>) {
        self.outcome = match answer {
            Ok(Report::Limits(p)) => {
                self.plan = Some(p);
                Outcome::Limits
            }
            Ok(Report::Nothing) => Outcome::Nothing,
            Ok(Report::Spent) => Outcome::Spent,
            Err(o) => o,
        };
    }
}

/// What is known from asking so far.
pub fn known() -> (Option<Plan>, Outcome) {
    let m = MEMORY.lock().unwrap();
    (m.plan.clone(), m.outcome)
}
/// Whoever switches it off and on again wants another try, unless that would cost something or bring nothing new.
pub fn forget_failure() {
    let mut m = MEMORY.lock().unwrap();
    if matches!(m.outcome, Outcome::Missing | Outcome::Old | Outcome::Silent | Outcome::Nothing) {
        *m = Memory { plan: m.plan.take(), ..Memory::NEW };
    }
}
/// Ask if it is time to, which takes a moment. `true` if there is something new to tell.
pub fn claude(seen: Option<i64>, who: Audience, warn: bool) -> bool {
    {
        let mut m = MEMORY.lock().unwrap();
        let now = util::now();
        if !m.due(now, seen, who, warn, used_since) {
            return false;
        }
        // Nobody else asks while this one waits for the answer.
        m.at = Some(now);
    }
    let answer = find().and_then(|exe| question(&exe, &util::data_dir(), PATIENCE));
    MEMORY.lock().unwrap().heard(answer);
    true
}
fn question(exe: &Path, dir: &Path, time: Duration) -> Result<Report, Outcome> {
    let a = os::ask::run(exe, &QUESTION, dir, time).map_err(|_| Outcome::Silent)?;
    match usage::claude_report(&a.text, util::now()) {
        Report::Nothing if !a.done => Err(Outcome::Silent),
        r => Ok(r),
    }
}

/// Whether Claude Code has written to a conversation after that moment, wherever it runs.
fn used_since(t: i64) -> bool {
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten();
    let late = |f: std::fs::DirEntry| {
        let at = f.metadata().ok().and_then(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok());
        at.is_some_and(|d| d.as_secs() as i64 > t) && f.path().extension().is_some_and(|e| e == "jsonl")
    };
    list(&crate::install::claude_home().join("projects")).any(|d| list(&d.path()).any(late))
}

/// The newest Claude Code on this computer.
fn find() -> Result<PathBuf, Outcome> {
    newest(places(), |p| {
        let p = p.to_string_lossy();
        // The Claude app is called `claude.exe` too, and would open a window.
        os::wins::says(&p, "ProductName").filter(|n| n == "Claude Code").and_then(|_| version(&os::wins::says(&p, "ProductVersion")?))
    })
}
fn newest(all: Vec<PathBuf>, about: impl Fn(&Path) -> Option<Version>) -> Result<PathBuf, Outcome> {
    let (v, p) = all.into_iter().filter_map(|p| Some((about(&p)?, p))).max_by_key(|x| x.0).ok_or(Outcome::Missing)?;
    if v >= OLDEST {
        Ok(p)
    } else {
        Err(Outcome::Old)
    }
}
fn version(s: &str) -> Option<Version> {
    let mut n = s.split('.').map(|n| n.trim().parse().ok());
    Some([n.next()??, n.next()??, n.next()??])
}
/// Where it may be: installed by itself, by npm, inside the extension for VS Code and whatever is made from that, and next to the Claude app.
fn places() -> Vec<PathBuf> {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute());
    let home = var("USERPROFILE");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).filter(|d| d.is_absolute()).collect();
    dirs.extend(home.iter().map(|h| h.join(r".local\bin")));
    dirs.extend(var("APPDATA").map(|d| d.join("npm")));
    // npm puts a script on the path. The program it starts lies next to it.
    let mut all: Vec<PathBuf> = dirs.iter().flat_map(|d| [d.join("claude.exe"), d.join(r"node_modules\@anthropic-ai\claude-code\bin\claude.exe")]).collect();
    let list = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    let named = |p: &Path, start: &str| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(start));
    for editor in home.into_iter().flat_map(list).filter(|p| named(p, ".")) {
        all.extend(list(editor.join("extensions")).filter(|p| named(p, "anthropic.claude-code-")).map(|p| p.join(r"resources\native-binary\claude.exe")));
    }
    // The Claude app brings one of its own, in a folder for its version and there perhaps in one more.
    let editions = var("LOCALAPPDATA").into_iter().flat_map(|l| {
        let packages = list(l.join("Packages")).filter(|p| named(p, "Claude_")).map(|p| p.join(r"LocalCache\Roaming\Claude"));
        list(l.join("Claude-Data")).chain(packages).collect::<Vec<_>>()
    });
    for version in editions.chain(var("APPDATA").map(|d| d.join("Claude"))).flat_map(|d| list(d.join("claude-code"))) {
        all.extend(list(version.clone()).map(|d| d.join("claude.exe")));
        all.push(version.join("claude.exe"));
    }
    all.retain(|p| p.is_file());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_when_it_is_worth_it() {
        let (used, idle) = (|_: i64| true, |_: i64| false);
        let m = |at, outcome| Memory { at, outcome, plan: None };
        let new = m(None, Outcome::None);
        assert!(new.due(5000, None, Audience::Bar, false, used) && new.due(5000, Some(4000), Audience::Panel, false, idle));
        assert!(!new.due(5000, None, Audience::Nobody, false, used), "nobody sees it");
        assert!(!new.due(5000, None, Audience::Bar, false, idle), "nothing can have changed");
        assert!(!new.due(5000, Some(4500), Audience::Panel, false, used), "the status line or T3 Code has just told");
        // A failure waits as long as an answer does.
        for o in [Outcome::Limits, Outcome::Missing, Outcome::Silent, Outcome::Nothing] {
            assert!(!m(Some(4500), o).due(5000, None, Audience::Panel, false, used) && m(Some(4400), o).due(5000, None, Audience::Panel, false, used), "{o:?}");
        }
        // The clock was set back.
        assert!(m(Some(9000), Outcome::Limits).due(5000, Some(9000), Audience::Panel, false, used));
        assert!(m(Some(4000), Outcome::Limits).due(5000, None, Audience::Bar, false, |t| t == 4000), "used since the last question");
        assert!(!m(Some(0), Outcome::Spent).due(1 << 40, None, Audience::Panel, false, used), "never again");
    }
    #[test]
    fn looks_now_and_then_for_whoever_wants_a_warning() {
        let due = |at, seen, who, warn| Memory { at, outcome: Outcome::Limits, plan: None }.due(5000, seen, who, warn, |_| false);
        assert!(due(Some(3200), None, Audience::Bar, true) && !due(Some(3201), None, Audience::Bar, true), "every half hour");
        assert!(!due(Some(3200), None, Audience::Bar, false), "nobody wants to know");
        assert!(!due(Some(3200), None, Audience::Nobody, true), "a game or a full screen window is in front");
        assert!(!due(Some(3200), Some(4000), Audience::Bar, true), "somebody else has told in the meantime");
        assert!(due(None, None, Audience::Bar, true) && due(Some(9000), None, Audience::Bar, true), "never asked, and the clock set back");
        assert!(!Memory { at: Some(0), outcome: Outcome::Spent, plan: None }.due(5000, None, Audience::Bar, true, |_| true), "never again");
    }
    #[test]
    fn takes_the_newest_program_that_knows_the_question() {
        let of = |all: &[&str]| newest(all.iter().map(PathBuf::from).collect(), |p| version(p.to_str()?));
        assert_eq!(of(&["2.1.99", "2.1.358.0", "2.1.217"]), Ok("2.1.358.0".into()));
        assert_eq!((of(&["2.1.168", "1.9.999"]), of(&["2.1.169"])), (Err(Outcome::Old), Ok("2.1.169".into())));
        assert_eq!((of(&[]), of(&["", "2.1", "2.x.400"])), (Err(Outcome::Missing), Err(Outcome::Missing)));
    }
    /// A program that prints this, and writes down that it was started and with what.
    fn fake(name: &str, script: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("smooth-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("claude.cmd");
        std::fs::write(&exe, format!("@echo off\r\necho %*>>\"%~dp0asked.txt\"\r\n{script}\r\n")).unwrap();
        (exe, dir)
    }
    /// What `claude` does, with this program. How often it was started.
    fn ask_three_times(exe: &Path, dir: &Path) -> (Memory, usize) {
        let mut m = Memory::NEW;
        for now in [10_000, 20_000, 30_000] {
            if m.due(now, None, Audience::Panel, false, |_| true) {
                m.at = Some(now);
                m.heard(question(exe, dir, PATIENCE));
            }
        }
        let asked = std::fs::read_to_string(dir.join("asked.txt")).unwrap();
        assert!(asked.lines().all(|l| l.trim() == "-p /usage --output-format stream-json --verbose --safe-mode --no-session-persistence --tools \"\""), "{asked}");
        let _ = std::fs::remove_dir_all(dir);
        (m, asked.lines().count())
    }
    #[test]
    fn never_asks_again_once_it_cost_something() {
        let (exe, dir) = fake("spent", r#"echo {"type":"result","num_turns":1,"total_cost_usd":0.01}"#);
        let (m, n) = ask_three_times(&exe, &dir);
        assert_eq!((m.outcome, n), (Outcome::Spent, 1));
        let (exe, dir) = fake("free", r#"echo {"usage_report":{"rate_limits":{"limits":[{"group":"session","percent":7}]}}}"#);
        let (m, n) = ask_three_times(&exe, &dir);
        assert_eq!((m.outcome, m.plan.unwrap().windows[0].used, n), (Outcome::Limits, 7.0, 3));
    }
    #[test]
    fn gives_up_on_one_that_hangs() {
        let (exe, dir) = fake("hangs", "ping -n 300 127.0.0.1 >nul");
        let since = std::time::Instant::now();
        assert_eq!(question(&exe, &dir, Duration::from_secs(2)), Err(Outcome::Silent));
        assert!(since.elapsed() < Duration::from_secs(8));
        let _ = std::fs::remove_dir_all(dir);
    }
    /// Asks the Claude Code of this computer: `cargo test -p smooth-shell really -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn really_asks() {
        let since = std::time::Instant::now();
        println!("used in the last day: {}, looked up in {:?}", used_since(util::now() - 86400), since.elapsed());
        let since = std::time::Instant::now();
        println!("nothing since tomorrow: {}, looked up in {:?}", !used_since(util::now() + 86400), since.elapsed());
        let since = std::time::Instant::now();
        let exe = find().unwrap();
        println!("{} in {:?}", exe.display(), since.elapsed());
        let since = std::time::Instant::now();
        let Ok(Report::Limits(p)) = question(&exe, &std::env::temp_dir(), PATIENCE) else { panic!("no limits") };
        for w in &p.windows {
            println!("{} {}%, resets in {}", crate::views::widgets::window_name(w), w.used, smooth_core::date::span(w.resets_at - util::now()));
        }
        println!("answered in {:?}", since.elapsed());
    }
}
