//! What runs on a battery next to the computer: controllers, mice, keyboards, headphones. How to read
//! what they answer, which of two answers to believe, and when one of them is worth a word.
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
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
                if o.charge.rough || d.charge.charging && !d.charge.rough {
                    *o = d;
                }
            }
            _ => out.push(d),
        }
    }
    out.sort_by_key(|d| (d.kind, d.name.to_lowercase()));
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
    here: Option<HashSet<String>>,
}
impl Warner {
    /// How far above the limit a battery has to climb before it can run low again.
    const CLIMB: u8 = 10;

    /// The most urgent first. Without `aloud` nobody would see it: a low battery then waits, the rest is no news later.
    pub fn news<'a>(&mut self, all: &'a [Device], want: Wanted, aloud: bool) -> Vec<(News, &'a Device)> {
        let mut out = vec![];
        for d in all {
            let c = &d.charge;
            if c.charging || c.level >= want.low.saturating_add(Self::CLIMB) {
                self.low.remove(&d.name);
            }
            let low = c.level <= want.low && want.low > 0 && !c.charging && aloud && self.low.insert(d.name.clone());
            let full = c.level == 100 && self.filling.remove(&d.name);
            match c.level {
                0..=99 if c.charging => _ = self.filling.insert(d.name.clone()),
                0..=99 => _ = self.filling.remove(&d.name),
                _ => {}
            }
            // Mice and keyboards wake up all day long; these two are switched on by somebody.
            let here = matches!(d.kind, Kind::Pad | Kind::Headphones) && self.here.as_ref().is_some_and(|h| !h.contains(&d.name));
            let news = match () {
                _ if low => News::Low,
                _ if full && want.full && aloud => News::Full,
                _ if here && want.here && aloud => News::Here,
                _ => continue,
            };
            out.push((news, d));
        }
        self.here = Some(all.iter().map(|d| d.name.clone()).collect());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, kind: Kind, level: u8) -> Device {
        Device { name: name.into(), kind, charge: Charge { level, rough: false, charging: false } }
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
    fn knows_what_it_is() {
        assert_eq!(
            [Kind::classic(4, 6), Kind::classic(5, 0x10), Kind::classic(5, 0x20), Kind::classic(5, 2), Kind::classic(2, 3)],
            [Kind::Headphones, Kind::Keyboard, Kind::Mouse, Kind::Pad, Kind::Other]
        );
        assert_eq!([Kind::low_energy(15, 1), Kind::low_energy(15, 4), Kind::low_energy(3, 0)], [Kind::Keyboard, Kind::Pad, Kind::Other]);
    }
}
