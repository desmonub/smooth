//! What the pill and the panel say to whoever sits down, or is still sitting there.
use crate::date::minutes;
use crate::i18n::tr;

/// A few for each part of the day, another one each day. At night nobody who reads it is asleep,
/// so it is never "good night". `{}` is the name.
pub fn greeting(now: i64, name: &str) -> String {
    let lines: &[&str] = match minutes(now) / 60 {
        5..=11 => &[tr("Good morning, {}"), tr("Morning, {}"), tr("New day, {}")],
        12..=17 => &[tr("Good afternoon, {}"), tr("Back at it, {}"), tr("How is it going, {}?")],
        18..=22 => &[tr("Good evening, {}"), tr("Evening, {}"), tr("Still going, {}?")],
        _ => &[tr("Still up, {}?"), tr("Night shift, {}"), tr("Working late, {}"), tr("One more thing, {}?")],
    };
    // The day turns at five in the morning: one night has one greeting.
    let day = (now - 5 * 3600).div_euclid(24 * 3600);
    let line = lines[day.rem_euclid(lines.len() as i64) as usize];
    if name.is_empty() {
        line.replace(", {}", "")
    } else {
        line.replace("{}", name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    #[test]
    fn nobody_awake_is_sent_to_bed() {
        let day = Date::new(2026, 12, 25);
        let all: Vec<String> = (0..12 * 24).map(|h| greeting(day.at(h * 60), "Ann")).collect();
        assert!(all.iter().all(|g| g.contains(", Ann") && !g.contains("night,")), "{all:?}");
        let night = |d: i64| greeting(day.add(d).at(23 * 60 + 30), "Ann");
        assert_eq!(night(0), greeting(day.add(1).at(4 * 60 + 59), "Ann"), "the same until the morning");
        assert_ne!(night(0), night(1));
        assert_eq!(greeting(day.at(0), "Ann").replace(", Ann", ""), greeting(day.at(0), ""));
    }
}
