//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::devices::{Device, Kind};
use crate::feeds::Town;
use crate::folders::{self, Folder};
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl });
choice!(Size { Normal, Small, Large, Larger });
choice!(
    /// How much of what is on it the shelf shows: small icons, or previews on a panel and an island with more room.
    ShelfSize { Small, Large }
);
choice!(Engine { Google, DuckDuckGo, Bing, Brave });
choice!(
    /// What the island of batteries shows for each device: a ring, or also what is left beside it.
    BatteryShow { Rings, Numbers }
);

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    Batteries,
    Shelf,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::Batteries,
        Island::Shelf,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub rows: Rows,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub batteries: Batteries,
}

/// What the batteries show and say, beyond the warnings, which are under `[alerts]` where they always were.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Batteries {
    pub show: BatteryShow,
    /// Where only a few steps are known, a number marked as an estimate instead of a word.
    pub steps_as_numbers: bool,
    /// A sound with each message about a battery.
    pub sound: bool,
    pub controllers: bool,
    pub mice: bool,
    pub keyboards: bool,
    pub headphones: bool,
    /// No device is ever asked anything; only what arrives by itself is read.
    pub listen_only: bool,
    /// Ids of devices that are left out.
    pub hidden: Vec<String>,
    /// Names of one's own, by id.
    pub names: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    /// Percentages on the sliders for brightness and volume.
    pub numbers: bool,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    /// The island of background icons is an arrow that opens them, beside those that are pinned.
    pub tray_arrow: bool,
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
                // Only this one was asked for, not all of them.
                self.tray_arrow = true;
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub shelf: bool,
    pub shelf_size: ShelfSize,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

/// The buttons at the end of each row in the stash and among the recent files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rows {
    pub folder: bool,
    pub more: bool,
    pub remove: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
    /// Folders in that list, in this order.
    pub folders: Vec<Folder>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
    /// At how many percent a battery is worth a word; 0 is never.
    pub battery_low: u8,
    /// Also when a controller or headphones are switched on, and when something is fully charged.
    pub battery_on: bool,
    pub battery_full: bool,
}

/// Where the shelf is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Off,
    /// A tab in what the pill opens.
    Pill,
    /// An island of its own.
    Bar,
}

/// Where the icons of programs in the background are, besides Quick settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tray {
    Quick,
    /// An island with an arrow that opens them, and those that are pinned.
    Arrow,
    /// An island with the icons on it, as many as there is room for.
    Bar,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Ask the Claude Code on this computer. Off, because that starts another program.
    pub ask: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            numbers: true,
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Ai],
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            tray_arrow: false,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, shelf: true, shelf_size: ShelfSize::Small, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for Rows {
    fn default() -> Self {
        Self { folder: false, more: false, remove: true }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true, folders: vec![] }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![], battery_low: 20, battery_on: true, battery_full: true }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, ask: false, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Default for Batteries {
    fn default() -> Self {
        Self {
            show: BatteryShow::Rings,
            steps_as_numbers: false,
            sound: false,
            controllers: true,
            mice: true,
            keyboards: true,
            headphones: true,
            listen_only: false,
            hidden: vec![],
            names: BTreeMap::new(),
        }
    }
}
impl Batteries {
    /// Whether devices of this kind are wanted. What is of no known kind always is.
    pub fn kind(&self, k: Kind) -> bool {
        match k {
            Kind::Pad => self.controllers,
            Kind::Mouse => self.mice,
            Kind::Keyboard => self.keyboards,
            Kind::Headphones => self.headphones,
            Kind::Other => true,
        }
    }
    /// A device found in several ways has several ids; any of them will do.
    pub fn is_hidden(&self, ids: &[String]) -> bool {
        ids.iter().any(|i| self.hidden.contains(i))
    }
    pub fn hide(&mut self, ids: &[String], hide: bool) {
        self.hidden.retain(|i| !ids.contains(i));
        if hide {
            self.hidden.extend(ids.iter().cloned());
        }
    }
    pub fn name_of(&self, ids: &[String]) -> Option<&str> {
        ids.iter().find_map(|i| self.names.get(i)).map(String::as_str)
    }
    /// An empty name gives a device its own name back.
    pub fn rename(&mut self, ids: &[String], name: &str) {
        for i in ids {
            match name.trim() {
                "" => drop(self.names.remove(i)),
                n => drop(self.names.insert(i.clone(), n.into())),
            }
        }
    }
    /// Those of all that was found that the bar, the panel and the messages are about, under the names chosen for them.
    pub fn wanted(&self, found: &[Device]) -> Vec<Device> {
        let wanted = found.iter().filter(|d| self.kind(d.kind) && !self.is_hidden(&d.ids));
        wanted
            .map(|d| {
                let mut d = d.clone();
                if let Some(n) = self.name_of(&d.ids) {
                    d.name = n.into();
                }
                d
            })
            .collect()
    }
}

impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
    /// The same in words, for a limit of which `used` per cent are gone: "62% used" or "38% left".
    /// A number on its own could be read either way.
    pub fn says(&self, used: f32) -> String {
        let n = (self.shown(used / 100.0).clamp(0.0, 1.0) * 100.0).round() as u32;
        let words = match self.count {
            Count::Left => tr("{} left"),
            Count::Used => tr("{} used"),
        };
        words.replace("{}", &format!("{n}%"))
    }
}
impl Config {
    /// An island of the shelf takes the place of its tab, so that it is never in two places.
    pub fn shelf(&self) -> Shelf {
        match self.home.shelf {
            _ if self.bar.order.contains(&Island::Shelf) => Shelf::Bar,
            true => Shelf::Pill,
            false => Shelf::Off,
        }
    }
    pub fn large_shelf(&self) -> bool {
        self.home.shelf_size == ShelfSize::Large
    }
    pub fn put_shelf(&mut self, to: Shelf) {
        self.home.shelf = to != Shelf::Off;
        if to != Shelf::Bar {
            self.bar.order.retain(|i| *i != Island::Shelf);
        } else if self.shelf() != Shelf::Bar {
            self.bar.order.push(Island::Shelf);
        }
    }
    pub fn tray(&self) -> Tray {
        match self.bar.tray_arrow {
            _ if !self.bar.order.contains(&Island::Tray) => Tray::Quick,
            true => Tray::Arrow,
            false => Tray::Bar,
        }
    }
    pub fn put_tray(&mut self, to: Tray) {
        self.bar.tray_arrow = to == Tray::Arrow;
        if to == Tray::Quick {
            self.bar.order.retain(|i| *i != Island::Tray);
        } else if !self.bar.order.contains(&Island::Tray) {
            self.bar.order.push(Island::Tray);
        }
    }
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            rows: section(&t, "rows"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            batteries: section(&t, "batteries"),
        };
        c.repair();
        c
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        folders::tidy(&mut self.search.folders);
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        c.search.folders = vec![Folder { name: "Games".into(), apps: vec!["steam://rungameid/1".into(), r"{7C5A}\go.exe".into()] }];
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    fn device(id: &str, kind: Kind) -> Device {
        Device { ids: vec![id.into()], name: id.into(), kind, charge: crate::devices::Charge { level: 50, rough: false, charging: false } }
    }
    #[test]
    fn older_settings_keep_their_batteries() {
        let c = Config::parse("[alerts]\nbattery_low = 30\nbattery_on = false\n");
        assert_eq!((c.alerts.battery_low, c.alerts.battery_on, c.alerts.battery_full, &c.batteries), (30, false, true, &Batteries::default()));
        assert!(!c.batteries.steps_as_numbers && !c.batteries.sound && !c.batteries.listen_only);
        let b = Config::parse("[batteries]\nshow = \"numbers\"\nsteps_as_numbers = true\nlisten_only = true\nmice = \"no\"\n").batteries;
        assert_eq!((b.show, b.steps_as_numbers, b.listen_only, b.mice, b.sound), (BatteryShow::Numbers, true, true, true, false));
        let mut c = Config::default();
        c.batteries.listen_only = true;
        c.batteries.hide(&["a".into()], true);
        c.batteries.rename(&[r"\\?\hid#vid_046d&pid_c547#{4d1e55b2}#1".into()], "Desk mouse");
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn a_kind_that_is_off_is_left_out() {
        let all = [device("pad", Kind::Pad), device("mouse", Kind::Mouse), device("keys", Kind::Keyboard), device("ears", Kind::Headphones), device("else", Kind::Other)];
        let left = |b: Batteries| b.wanted(&all).into_iter().map(|d| d.name).collect::<Vec<_>>();
        assert_eq!(left(Batteries::default()).len(), 5);
        assert_eq!(left(Batteries { controllers: false, keyboards: false, ..Default::default() }), ["mouse", "ears", "else"]);
        assert_eq!(left(Batteries { mice: false, headphones: false, ..Default::default() }), ["pad", "keys", "else"]);
    }
    #[test]
    fn one_device_is_hidden_or_renamed_by_any_of_its_ids() {
        let both = Device { ids: vec!["air".into(), "cable".into()], ..device("G502", Kind::Mouse) };
        let all = [both.clone(), device("other", Kind::Mouse)];
        let mut b = Batteries::default();
        b.rename(&both.ids, "  Desk  ");
        assert_eq!(b.wanted(&all)[0].name, "Desk");
        assert_eq!(b.name_of(&["cable".into()]), Some("Desk"), "found only one way");
        b.rename(&both.ids, " ");
        assert!(b.names.is_empty());
        b.hide(&both.ids, true);
        b.hide(&both.ids, true);
        assert_eq!((b.hidden.len(), b.wanted(&all).len(), b.is_hidden(&["air".into()])), (2, 1, true));
        b.hide(&both.ids, false);
        assert_eq!((b.hidden.len(), b.wanted(&all).len()), (0, 2));
    }
    #[test]
    fn no_program_is_asked_unless_somebody_wants_it() {
        assert!(!Config::parse("[ai]\ncodex = false\n").ai.ask && Config::parse("[ai]\nask = true\n").ai.ask);
    }
    #[test]
    fn folders_are_optional() {
        let c = Config::parse("[search]\nrecent = false\n");
        assert!(!c.search.recent && c.search.all_apps && c.search.folders.is_empty());
        let c = Config::parse("[search]\nrecent = false\n[[search.folders]]\nname = \"Games\"\napps = [\"go\"]\n[[search.folders]]\nname = \"Empty\"\n");
        assert_eq!((c.search.recent, c.search.folders), (false, vec![Folder { name: "Games".into(), apps: vec!["go".into()] }]));
        // Anything else there costs only the folders.
        let c = Config::parse("[search]\nrecent = false\nfolders = 3\n");
        assert!(!c.search.recent && c.search.folders.is_empty());
    }
    #[test]
    fn rows_have_only_the_x_until_told_otherwise() {
        let rows = |s: &str| Config::parse(s).rows;
        // A file from before there was a choice, one with a slip in it, and one with everything the other way round.
        assert_eq!(rows("[home]\nstash = true\n"), Rows { folder: false, more: false, remove: true });
        assert_eq!(rows("[rows]\nfolder = \"yes\"\nmore = true\n"), Rows { folder: false, more: true, remove: true });
        let c = Config { rows: Rows { folder: true, more: true, remove: false }, ..Config::default() };
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn the_shelf_is_in_one_place() {
        let mut c = Config::default();
        assert_eq!(c.shelf(), Shelf::Pill);
        for to in [Shelf::Bar, Shelf::Bar, Shelf::Pill, Shelf::Bar, Shelf::Off, Shelf::Pill] {
            c.put_shelf(to);
            assert_eq!(c.shelf(), to);
            assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Shelf).count(), (to == Shelf::Bar) as usize);
        }
        // Its island switched off by hand, it is back in the pill.
        c.put_shelf(Shelf::Bar);
        c.bar.order.pop();
        assert_eq!(c.shelf(), Shelf::Pill);
    }
    #[test]
    fn the_shelf_is_small_until_told_otherwise() {
        let large = |s: &str| Config::parse(s).large_shelf();
        // A file from before there was a choice, one with a large shelf, one with a slip in it.
        assert_eq!([large("[home]\nshelf = true\n"), large("[home]\nshelf_size = \"large\"\n"), large("[home]\nshelf_size = \"huge\"\n")], [false, true, false]);
        let c = Config::parse("[home]\nshelf_size = \"huge\"\ntodo = false\n");
        assert!(!c.home.todo && c.home.shelf);
    }
    #[test]
    fn background_icons_come_out_where_they_are_told_to() {
        assert_eq!(Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\", \"shelf\"]\n").tray(), Tray::Quick, "older settings change nothing");
        let mut c = Config::parse("[bar]\norder = [\"status\", \"tray\", \"pill\", \"apps\"]\n");
        assert_eq!(c.tray(), Tray::Bar);
        // It keeps its place when only the look of it changes, and starts at the end.
        c.put_tray(Tray::Arrow);
        assert_eq!((c.tray(), c.bar.order[1]), (Tray::Arrow, Island::Tray));
        c.put_tray(Tray::Quick);
        assert_eq!((c.tray(), c.bar.order.contains(&Island::Tray)), (Tray::Quick, false));
        // One that is pinned does not bring all the others along.
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.tray(), Tray::Arrow);
        c.put_tray(Tray::Quick);
        c.put_shelf(Shelf::Bar);
        c.put_tray(Tray::Bar);
        assert!(c.bar.order.ends_with(&[Island::Shelf, Island::Tray]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_share_says_what_it_is() {
        let ai = |count| Ai { count, ..Ai::default() };
        assert_eq!((ai(Count::Used).says(62.0), ai(Count::Left).says(62.0)), ("62% used".into(), "38% left".into()));
        assert_eq!((ai(Count::Used).says(130.0), ai(Count::Left).says(130.0)), ("100% used".into(), "0% left".into()));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
