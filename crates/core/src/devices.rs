//! What runs on a battery next to the computer: controllers, mice, keyboards, headphones. How to read
//! what they answer, which of two answers to believe, and when one of them is worth a word.
use crate::i18n::tr;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Pad,
    Mouse,
    Keyboard,
    Headphones,
    #[default]
    Other,
}
impl Kind {
    /// From the class a Bluetooth device gives itself.
    pub fn classic(major: u16, minor: u16) -> Kind {
        match major {
            4 => Kind::Headphones,
            // The upper two bits tell keyboards and mice, the lower four the rest.
            5 => match (minor >> 4 & 3, minor & 15) {
                (1 | 3, _) => Kind::Keyboard,
                (2, _) => Kind::Mouse,
                (_, 1 | 2) => Kind::Pad,
                _ => Kind::Other,
            },
            _ => Kind::Other,
        }
    }
    /// An Xbox pad that does not say what it is must still be one, or XInput lists it a second time.
    pub fn or_by_name(self, name: &str) -> Kind {
        match self {
            Kind::Other if name.to_lowercase().contains("xbox") => Kind::Pad,
            k => k,
        }
    }
    /// From what a Bluetooth LE device says it looks like.
    pub fn low_energy(category: u16, sub: u16) -> Kind {
        match (category, sub) {
            (15, 1) => Kind::Keyboard,
            (15, 2) => Kind::Mouse,
            (15, 3 | 4) => Kind::Pad,
            (33 | 34 | 37, _) => Kind::Headphones,
            _ => Kind::Other,
        }
    }
}

/// What is left in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charge {
    /// 0–100.
    pub level: u8,
    /// It only knows a few steps, so the number is not worth showing.
    pub rough: bool,
    pub charging: bool,
}
impl Charge {
    pub const LOW: u8 = 20;

    pub fn low(&self) -> bool {
        self.level <= Self::LOW && !self.charging
    }
    /// What is left, as well as it is known. A percentage that was reported is shown as it is. Where only steps
    /// are known it is a word, or with `numbers` the number the bar is drawn with, marked as an estimate.
    pub fn says(&self, numbers: bool) -> String {
        match self.level {
            l if !self.rough => format!("{l}%"),
            l if numbers => format!("~{l}%"),
            0..=10 => tr("Nearly empty").into(),
            11..=Self::LOW => tr("Low").into(),
            21..=80 => tr("Medium").into(),
            _ => tr("Full").into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// What tells it from another of the same name. More than one where it was found in more than one way.
    pub ids: Vec<String>,
    pub name: String,
    pub kind: Kind,
    pub charge: Charge,
}

/// One list out of what was found in different ways. The same thing may be there twice: over its own
/// cable and over the air, or by name and as a nameless Xbox pad. The better number stays.
pub fn merge(found: Vec<Device>) -> Vec<Device> {
    let mut out: Vec<Device> = vec![];
    for d in found {
        match out.iter_mut().find(|o| o.name.eq_ignore_ascii_case(&d.name) && o.kind == d.kind) {
            // Two pads of the same make are two pads.
            Some(o) if o.charge.rough != d.charge.rough || o.kind != Kind::Pad => {
                let mut ids = std::mem::take(&mut o.ids);
                ids.extend(d.ids.iter().filter(|i| !ids.contains(i)).cloned().collect::<Vec<_>>());
                ids.sort();
                if o.charge.rough || d.charge.charging && !d.charge.rough {
                    *o = d;
                }
                o.ids = ids;
            }
            _ => out.push(d),
        }
    }
    out.sort_by_key(|d| (d.kind, d.name.to_lowercase(), d.ids.clone()));
    out
}

/// What there is to say about a battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum News {
    Low,
    Full,
    /// Switched on just now.
    Here,
}
/// What someone wants to hear about: from how many percent down, 0 for never, and the other two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub low: u8,
    pub full: bool,
    pub here: bool,
}

/// Remembers what has been said, so that nothing is said twice.
#[derive(Default)]
pub struct Warner {
    low: HashSet<String>,
    filling: HashSet<String>,
    /// Who was there the last time; nobody has looked yet when it is none.
    here: Option<Vec<Device>>,
    waiting: bool,
}
impl Warner {
    /// How far above the limit a battery has to climb before it can run low again.
    const CLIMB: u8 = 10;

    /// A low battery has not been mentioned yet: ask again with the same list once it can be heard.
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// The list changed because of the settings, so who turns up in the next one was not switched on just now.
    pub fn start_over(&mut self) {
        self.here = None;
    }

    /// The most urgent first. Without `aloud` nobody would see it: a low battery then waits, the rest is no news later.
    /// Only one low battery comes at a time, so that each gets its turn to be heard.
    pub fn news<'a>(&mut self, all: &'a [Device], want: Wanted, aloud: bool) -> Vec<(News, &'a Device)> {
        let among = |set: &HashSet<String>, d: &Device| d.ids.iter().any(|i| set.contains(i));
        let mut out = vec![];
        let mut unsaid = vec![];
        for d in all {
            let c = &d.charge;
            if c.charging || c.level >= want.low.saturating_add(Self::CLIMB) {
                d.ids.iter().for_each(|i| _ = self.low.remove(i));
            }
            if c.level <= want.low && want.low > 0 && !c.charging {
                if among(&self.low, d) {
                    // Also under the other ways it is found, so that it stays said when one of them goes.
                    self.low.extend(d.ids.iter().cloned());
                } else {
                    unsaid.push(d);
                }
            }
            let full = c.level == 100 && among(&self.filling, d);
            match c.level {
                0..=99 if c.charging => self.filling.extend(d.ids.iter().cloned()),
                _ => d.ids.iter().for_each(|i| _ = self.filling.remove(i)),
            }
            // Mice and keyboards wake up all day long; these two are switched on by somebody. One that only
            // came another way, by cable now and not over the air, leaves as many of that name as before.
            let here = matches!(d.kind, Kind::Pad | Kind::Headphones)
                && self.here.as_ref().is_some_and(|h| {
                    let named = |l: &[Device]| l.iter().filter(|o| o.name == d.name).count();
                    !h.iter().any(|o| o.ids.iter().any(|i| d.ids.contains(i))) && named(h) < named(all)
                });
            let news = match () {
                _ if full && want.full && aloud => News::Full,
                _ if here && want.here && aloud => News::Here,
                _ => continue,
            };
            out.push((news, d));
        }
        self.here = Some(all.to_vec());
        unsaid.sort_by_key(|d| d.charge.level);
        if let Some(d) = unsaid.first().filter(|_| aloud) {
            self.low.extend(d.ids.iter().cloned());
            out.retain(|(_, o)| !std::ptr::eq(*o, *d));
            out.push((News::Low, *d));
        }
        self.waiting = unsaid.len() > usize::from(aloud);
        out.sort_by_key(|(n, d)| (*n, d.charge.level));
        out
    }
}

/// The steps an Xbox pad knows.
pub fn xbox(step: u8) -> Charge {
    Charge { level: [5, 20, 60, 100][step.min(3) as usize], rough: true, charging: false }
}

/// A report of a DualSense, with its number in front. Over Bluetooth there is nothing about the battery in
/// the short reports it sends until some program asks for more.
pub fn dualsense(r: &[u8]) -> Option<Charge> {
    let status = match r.first()? {
        0x01 if r.len() >= 64 => r[53],
        0x31 => *r.get(54)?,
        _ => return None,
    };
    let state = status >> 4;
    let level = if state == 2 { 100 } else { ((status & 15) * 10 + 5).min(100) };
    // Above that it reports faults, and the number means nothing.
    (state <= 2).then_some(Charge { level, rough: false, charging: state > 0 })
}
/// The same for a DualShock 4.
pub fn dualshock(r: &[u8]) -> Option<Charge> {
    let status = match r.first()? {
        0x01 if r.len() >= 64 => r[30],
        0x11 => *r.get(32)?,
        _ => return None,
    };
    let (step, cable) = (status & 15, status & 16 != 0);
    let level = if step < 10 { step * 10 + 5 } else { 100 };
    (step <= 11).then_some(Charge { level, rough: false, charging: cable })
}

/// The ways a Logitech device may tell about its battery, best first.
pub const LOGITECH: [u16; 2] = [UNIFIED, STATUS];
const UNIFIED: u16 = 0x1004;
const STATUS: u16 = 0x1000;
/// Which of its functions to call for that.
pub fn logitech_call(feature: u16) -> u8 {
    (feature == UNIFIED) as u8
}
pub fn logitech(feature: u16, a: &[u8]) -> Option<Charge> {
    let &[first, second, third, ..] = a else { return None };
    match feature {
        // Percent, a step for those that do not know percents, and how it is being charged.
        UNIFIED => {
            let charging = (1..=3).contains(&third);
            Some(match first {
                1..=100 => Charge { level: first, rough: false, charging },
                _ => {
                    let level = [(8, 100), (4, 60), (2, 20), (1, 5)].iter().find(|s| second & s.0 != 0)?.1;
                    Charge { level, rough: true, charging }
                }
            })
        }
        // Percent, the next step down, and the state. While charging, some answer 0.
        STATUS => (first > 0 && first <= 100).then_some(Charge { level: first, rough: false, charging: (1..=4).contains(&third) }),
        _ => None,
    }
}
pub fn logitech_kind(n: u8) -> Kind {
    match n {
        0 | 2 => Kind::Keyboard,
        3..=5 => Kind::Mouse,
        8 => Kind::Headphones,
        11 | 12 => Kind::Pad,
        _ => Kind::Other,
    }
}

/// What a Razer mouse is asked: how full it is, and whether it is on its cable.
pub const RAZER_LEVEL: u8 = 0x80;
pub const RAZER_CABLE: u8 = 0x84;
/// The question as a feature report, with its number in front. Which mark a mouse listens to depends on its age.
pub fn razer_ask(mark: u8, what: u8) -> [u8; 91] {
    let mut q = [0; 91];
    (q[2], q[6], q[7], q[8]) = (mark, 2, 7, what);
    q[89] = razer_sum(&q);
    q
}
fn razer_sum(r: &[u8; 91]) -> u8 {
    r[3..89].iter().fold(0, |a, b| a ^ b)
}
pub enum Razer {
    /// 0–255.
    Says(u8),
    /// Ask for the answer again: it is not done yet.
    Busy,
    /// It sleeps, cannot do that, or this is the answer to somebody else.
    Nothing,
}
pub fn razer(q: &[u8; 91], a: &[u8; 91]) -> Razer {
    // All programs share one place for the answers.
    if a[2..9] != q[2..9] || a[89] != razer_sum(a) {
        return Razer::Nothing;
    }
    match a[1] {
        1 => Razer::Busy,
        2 => Razer::Says(a[10]),
        _ => Razer::Nothing,
    }
}
pub fn razer_charge(level: u8, cable: bool) -> Charge {
    Charge { level: ((level as u16 * 100 + 127) / 255) as u8, rough: false, charging: cable }
}

/// What a HyperX Cloud Alpha Wireless is asked. The answer comes back behind the same three bytes.
pub const HYPERX_OFF: u8 = 0x03;
pub const HYPERX_LEVEL: u8 = 0x0b;
pub const HYPERX_CABLE: u8 = 0x0c;
pub fn hyperx(what: u8, r: &[u8]) -> Option<u8> {
    match *r {
        [0x21, _, w, v, ..] if w == what => Some(v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, kind: Kind, level: u8) -> Device {
        Device { ids: vec![name.into()], name: name.into(), kind, charge: Charge { level, rough: false, charging: false } }
    }

    const ALL: Wanted = Wanted { low: 20, full: true, here: true };

    #[test]
    fn says_it_once_until_it_was_charged() {
        let mut w = Warner::default();
        let mut d = [device("Mouse", Kind::Mouse, 21), device("Pad", Kind::Pad, 9)];
        assert_eq!(w.news(&d, ALL, true).iter().map(|(n, d)| (*n, d.name.as_str())).collect::<Vec<_>>(), [(News::Low, "Pad")]);
        d[0].charge.level = 20;
        assert_eq!(w.news(&d, ALL, true).len(), 1);
        assert!(w.news(&d, ALL, true).is_empty());
        d[0].charge.level = 25;
        w.news(&d, ALL, true);
        d[0].charge.level = 20;
        assert!(w.news(&d, ALL, true).is_empty(), "a number that wavers is no news");
        d[1].charge.charging = true;
        assert!(w.news(&d, ALL, true).is_empty());
        d[1].charge.charging = false;
        assert_eq!(w.news(&d, ALL, true).len(), 1, "unplugged too early");
        // Switched off and on again, it is still the same battery.
        w.news(&[], ALL, true);
        assert_eq!(w.news(&d, ALL, true).iter().map(|n| n.0).collect::<Vec<_>>(), [News::Here]);
    }
    #[test]
    fn asks_at_the_limit_that_was_chosen() {
        let d = [device("Mouse", Kind::Mouse, 28)];
        let at = |low| Warner::default().news(&d, Wanted { low, ..ALL }, true).len();
        assert_eq!([at(0), at(20), at(30)], [0, 0, 1]);
        assert!(Warner::default().news(&[device("Mouse", Kind::Mouse, 0)], Wanted { low: 0, ..ALL }, true).is_empty());
    }
    #[test]
    fn a_low_battery_waits_until_somebody_looks() {
        let mut w = Warner::default();
        let d = [device("Pad", Kind::Pad, 9)];
        assert!(w.news(&d, ALL, false).is_empty());
        assert_eq!(w.news(&d, ALL, true), [(News::Low, &d[0])]);
    }
    #[test]
    fn a_low_battery_is_asked_about_again_after_the_quiet() {
        let mut w = Warner::default();
        let d = [device("Pad", Kind::Pad, 18)];
        assert!(w.news(&d, ALL, false).is_empty());
        assert!(w.waiting(), "nothing else will bring the list again");
        assert_eq!(w.news(&d, ALL, true), [(News::Low, &d[0])]);
        assert!(!w.waiting());
        assert!(w.news(&d, ALL, true).is_empty(), "once only");
        // One that was charged or went away meanwhile is not waited for.
        let mut w = Warner::default();
        w.news(&d, ALL, false);
        w.news(&[], ALL, false);
        assert!(!w.waiting());
    }
    #[test]
    fn two_of_the_same_name_are_two() {
        let pad = |id: &str, level| Device { ids: vec![id.into()], ..device("Pad", Kind::Pad, level) };
        let mut w = Warner::default();
        let mut d = [pad("one", 20), pad("two", 60)];
        assert_eq!(w.news(&d, ALL, true), [(News::Low, &d[0])]);
        for level in [19, 18, 17] {
            d[0].charge.level = level;
            assert!(w.news(&d, ALL, true).is_empty(), "the full one has nothing to do with it");
        }
        // The second one of a name is greeted like any other.
        let mut w = Warner::default();
        w.news(&d[..1], ALL, true);
        assert_eq!(w.news(&d, ALL, true), [(News::Here, &d[1])]);
    }
    #[test]
    fn several_low_at_once_each_get_their_turn() {
        let mut w = Warner::default();
        let d = [device("Mouse", Kind::Mouse, 15), device("Pad", Kind::Pad, 9), device("Keyboard", Kind::Keyboard, 20)];
        for n in [1, 0, 2] {
            assert_eq!(w.news(&d, ALL, true), [(News::Low, &d[n])]);
            assert_eq!(w.waiting(), n != 2);
        }
        assert!(w.news(&d, ALL, true).is_empty());
    }
    #[test]
    fn stays_said_whichever_way_it_is_found() {
        let way = |id: &str| Device { ids: vec![id.into()], ..device("G502", Kind::Mouse, 15) };
        let mut w = Warner::default();
        assert_eq!(w.news(&[way("air")], ALL, true).len(), 1);
        let both = merge(vec![way("cable"), way("air")]);
        assert_eq!(both[0].ids, ["air", "cable"]);
        assert!(w.news(&both, ALL, true).is_empty());
        assert!(w.news(&[way("cable")], ALL, true).is_empty());
        // A pad that moves to its cable has not just been switched on.
        let pad = |id: &str| Device { ids: vec![id.into()], ..device("Pad", Kind::Pad, 80) };
        w.news(&[pad("air")], ALL, true);
        w.news(&[pad("air")], ALL, true);
        assert!(w.news(&[pad("cable")], ALL, true).is_empty());
    }
    #[test]
    fn greets_what_was_switched_on() {
        let mut w = Warner::default();
        let d = [device("Pad", Kind::Pad, 80), device("Mouse", Kind::Mouse, 80)];
        assert!(w.news(&d[1..], ALL, true).is_empty());
        assert_eq!(w.news(&d, ALL, true), [(News::Here, &d[0])]);
        assert!(w.news(&d, ALL, true).is_empty());
        assert!(w.news(&d[..1], ALL, true).is_empty());
        assert!(w.news(&d, ALL, true).is_empty(), "a mouse that woke up");
        assert!(Warner::default().news(&d, ALL, true).is_empty(), "all of it was there before");
        w.news(&[], ALL, true);
        w.news(&d, ALL, false);
        assert!(w.news(&d, ALL, true).is_empty(), "too late to say so");
    }
    #[test]
    fn steps_are_words_until_numbers_are_asked_for() {
        assert_eq!([0, 1, 2, 3].map(|s| xbox(s).says(false)), ["Nearly empty", "Low", "Medium", "Full"]);
        assert_eq!([0, 1, 2, 3].map(|s| xbox(s).says(true)), ["~5%", "~20%", "~60%", "~100%"]);
        let exact = Charge { level: 60, rough: false, charging: true };
        assert_eq!([exact.says(false), exact.says(true)], ["60%", "60%"]);
        // What is written is what the bar is drawn with.
        for c in [xbox(2), logitech(UNIFIED, &[0, 2, 0, 0]).unwrap(), logitech(UNIFIED, &[79, 8, 0, 0]).unwrap()] {
            assert_eq!(c.says(true).trim_matches(['~', '%']), c.level.to_string());
        }
    }
    #[test]
    fn steps_run_low_like_numbers() {
        let at = |step, low| Warner::default().news(&[Device { charge: xbox(step), ..device("Pad", Kind::Pad, 0) }], Wanted { low, ..ALL }, true).len();
        assert_eq!([at(0, 10), at(1, 10), at(1, 20), at(2, 30)], [1, 0, 1, 0]);
    }
    #[test]
    fn a_changed_setting_switches_nothing_on() {
        let mut w = Warner::default();
        let d = [device("Pad", Kind::Pad, 80)];
        w.news(&[], ALL, true);
        w.start_over();
        assert!(w.news(&d, ALL, true).is_empty());
    }
    #[test]
    fn an_xbox_pad_is_a_pad() {
        assert_eq!(Kind::Other.or_by_name("Xbox Wireless Controller"), Kind::Pad);
        assert_eq!([Kind::Headphones.or_by_name("Xbox Wireless Headset"), Kind::Other.or_by_name("Speaker")], [Kind::Headphones, Kind::Other]);
    }
    #[test]
    fn says_when_it_is_full() {
        let mut w = Warner::default();
        let mut d = [device("Pad", Kind::Pad, 90)];
        d[0].charge.charging = true;
        assert!(w.news(&d, ALL, true).is_empty());
        d[0].charge.level = 100;
        assert_eq!(w.news(&d, ALL, true), [(News::Full, &d[0])]);
        assert!(w.news(&d, ALL, true).is_empty());
        // Unplugged half way, and full the next time it is seen.
        (d[0].charge.level, d[0].charge.charging) = (60, true);
        w.news(&d, ALL, true);
        d[0].charge.charging = false;
        w.news(&d, ALL, true);
        d[0].charge.level = 100;
        assert!(w.news(&d, ALL, true).is_empty());
    }
    #[test]
    fn believes_the_better_number() {
        let pad = |rough, level| Device { charge: Charge { level, rough, charging: false }, ..device("Xbox Wireless Controller", Kind::Pad, 0) };
        assert_eq!(merge(vec![pad(true, 60), pad(false, 48)]), [pad(false, 48)]);
        assert_eq!(merge(vec![pad(false, 48), pad(true, 60)]), [pad(false, 48)]);
        assert_eq!(merge(vec![pad(true, 60), pad(true, 20)]).len(), 2, "two people are playing");
        let mut cable = device("G502", Kind::Mouse, 80);
        cable.charge.charging = true;
        assert_eq!(merge(vec![device("G502", Kind::Mouse, 78), cable.clone()]), [cable]);
        let v = merge(vec![device("b", Kind::Headphones, 1), device("a", Kind::Headphones, 1), device("z", Kind::Mouse, 1)]);
        assert_eq!(v.iter().map(|d| d.name.as_str()).collect::<String>(), "zab");
    }
    #[test]
    fn reads_pads() {
        let c = |level, charging| Some(Charge { level, rough: false, charging });
        let with = |n: usize, id: u8, at: usize, v: u8| {
            let mut r = vec![0; n];
            (r[0], r[at]) = (id, v);
            r
        };
        assert_eq!(dualsense(&with(64, 1, 53, 0x07)), c(75, false));
        assert_eq!(dualsense(&with(64, 1, 53, 0x1a)), c(100, true));
        assert_eq!(dualsense(&with(78, 0x31, 54, 0x20)), c(100, true));
        assert_eq!(dualsense(&with(78, 0x31, 54, 0xf3)), None, "a fault");
        assert_eq!(dualsense(&with(10, 1, 9, 0x07)), None, "the short one has no battery in it");
        assert_eq!(dualshock(&with(64, 1, 30, 0x15)), c(55, true));
        assert_eq!(dualshock(&with(78, 0x11, 32, 0x0a)), c(100, false));
        assert_eq!(dualshock(&with(78, 0x11, 32, 0x0f)), None);
        assert!(dualsense(&[]).is_none() && dualshock(&[0x11, 0]).is_none());
        assert!(xbox(0).low() && xbox(1).low() && !xbox(2).low() && xbox(9).level == 100);
    }
    #[test]
    fn reads_logitech() {
        let c = |level, rough, charging| Some(Charge { level, rough, charging });
        assert_eq!(logitech(UNIFIED, &[79, 8, 0, 0]), c(79, false, false));
        assert_eq!(logitech(UNIFIED, &[40, 4, 1, 1]), c(40, false, true));
        assert_eq!(logitech(UNIFIED, &[0, 2, 0, 0]), c(20, true, false), "no percents, only steps");
        assert_eq!(logitech(UNIFIED, &[0, 0, 0, 0]), None);
        assert_eq!(logitech(STATUS, &[50, 20, 0]), c(50, false, false));
        assert_eq!(logitech(STATUS, &[0, 0, 1]), None);
        assert_eq!(logitech(0x2121, &[50, 20, 0]), None);
        assert_eq!(logitech(UNIFIED, &[50]), None);
    }
    #[test]
    fn reads_razer() {
        let q = razer_ask(0x1f, RAZER_LEVEL);
        assert_eq!((q[2], q[6..9].to_vec(), q[89]), (0x1f, vec![2, 7, 0x80], 0x85));
        // As a mouse behind a HyperPolling dongle answered.
        let mut a = q;
        (a[1], a[10]) = (2, 0xee);
        a[89] = razer_sum(&a);
        assert!(matches!(razer(&q, &a), Razer::Says(0xee)));
        assert_eq!(razer_charge(0xee, false), Charge { level: 93, rough: false, charging: false });
        assert_eq!([0, 255].map(|l| razer_charge(l, true).level), [0, 100]);
        a[1] = 1;
        assert!(matches!(razer(&q, &a), Razer::Busy));
        a[1] = 4;
        assert!(matches!(razer(&q, &a), Razer::Nothing), "it sleeps");
        a[1] = 2;
        assert!(matches!(razer(&razer_ask(0x1f, RAZER_CABLE), &a), Razer::Nothing), "asked by another program");
        a[10] = 1;
        assert!(matches!(razer(&q, &a), Razer::Nothing), "damaged");
    }
    #[test]
    fn reads_hyperx() {
        assert_eq!(hyperx(HYPERX_LEVEL, &[0x21, 0xbb, 0x0b, 87, 0]), Some(87));
        assert_eq!(hyperx(HYPERX_LEVEL, &[0x21, 0xbb, 0x0c, 1, 0]), None);
        assert_eq!(hyperx(HYPERX_LEVEL, &[0x21, 0xbb, 0x0b]), None);
    }
    #[test]
    fn knows_what_it_is() {
        assert_eq!(
            [Kind::classic(4, 6), Kind::classic(5, 0x10), Kind::classic(5, 0x20), Kind::classic(5, 2), Kind::classic(2, 3)],
            [Kind::Headphones, Kind::Keyboard, Kind::Mouse, Kind::Pad, Kind::Other]
        );
        assert_eq!([Kind::low_energy(15, 1), Kind::low_energy(15, 4), Kind::low_energy(3, 0)], [Kind::Keyboard, Kind::Pad, Kind::Other]);
    }
}
