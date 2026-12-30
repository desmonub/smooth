//! Background icons seen before. Asked for its icon again, as after every start of ours, a program may
//! stay silent: it sends the icon once in its life. What it sent then is kept, and used the next time.
use serde::{Deserialize, Serialize};

/// Enough for years of programs, small enough to read in no time.
const MOST: usize = 64;

/// Which icon of which program. A GUID stands for the number if there is one; 0 is none.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub exe: String,
    pub uid: u32,
    #[serde(with = "hex")]
    pub guid: u128,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub key: Key,
    /// The kind of window that owns it.
    pub class: String,
    pub callback: u32,
    pub version: u32,
    pub tip: String,
    /// Its picture: width, height, and four numbers for each point.
    pub size: (u32, u32),
    #[serde(with = "bytes")]
    pub picture: Vec<u8>,
    /// It answers when asked, so without an answer there is no icon.
    pub answers: bool,
}
/// Sorted by when they were last new, the newest at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory(Vec<Known>);

impl Memory {
    pub fn read(json: &str) -> Memory {
        let list: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
        Memory(list.into_iter().filter_map(|v| serde_json::from_value(v).ok()).filter(Known::sound).collect())
    }
    pub fn write(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }
    /// Remember it as it is now. Returns whether that is worth writing down at once: a new picture
    /// or text is not, some programs change them all the time.
    pub fn learn(&mut self, mut k: Known) -> bool {
        if !k.sound() {
            return false;
        }
        let Some(old) = self.0.iter_mut().find(|o| o.key == k.key) else {
            self.0.push(k);
            let over = self.0.len().saturating_sub(MOST);
            self.0.drain(..over);
            return true;
        };
        k.answers |= old.answers;
        let same = (&old.class, old.callback, old.version, old.answers) == (&k.class, k.callback, k.version, k.answers);
        *old = k;
        !same
    }
    pub fn forget(&mut self, k: &Key) -> bool {
        let n = self.0.len();
        self.0.retain(|o| o.key != *k);
        n != self.0.len()
    }
    /// Those of programs that would not say it if they had an icon, and have not.
    pub fn silent<'a>(&'a self, here: &'a [Key]) -> impl Iterator<Item = &'a Known> {
        // Some take another number with every start. Of those that look the same only the last one is still there.
        let last = |n: usize, k: &Known| !self.0[n + 1..].iter().any(|o| (&o.key.exe, &o.class, &o.tip) == (&k.key.exe, &k.class, &k.tip));
        let there = |k: &Known| self.0.iter().any(|o| here.contains(&o.key) && (&o.key.exe, &o.class, &o.tip) == (&k.key.exe, &k.class, &k.tip));
        self.0.iter().enumerate().filter(move |(n, k)| !k.answers && !here.contains(&k.key) && last(*n, k) && !there(k)).map(|(_, k)| k)
    }
    pub fn keep(&mut self, f: impl Fn(&Key) -> bool) {
        self.0.retain(|k| f(&k.key));
    }
}
impl Known {
    /// Whether there is something to show and somebody to tell about a click.
    fn sound(&self) -> bool {
        let (w, h) = self.size;
        self.callback != 0 && !self.key.exe.is_empty() && w > 0 && (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) == Some(self.picture.len())
    }
}

mod hex {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{v:x}"))
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<u128, D::Error> {
        u128::from_str_radix(&String::deserialize(d)?, 16).map_err(serde::de::Error::custom)
    }
}
mod bytes {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.iter().map(|b| format!("{b:02x}")).collect::<String>())
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        let t = String::deserialize(d)?;
        let digits: Option<Vec<u8>> = t.chars().map(|c| c.to_digit(16).map(|n| n as u8)).collect();
        Ok(digits.unwrap_or_default().as_chunks::<2>().0.iter().map(|d| d[0] << 4 | d[1]).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn icon(exe: &str, uid: u32) -> Known {
        Known {
            key: Key { exe: exe.into(), uid, guid: 0x70D5_F62D << 90 },
            class: "Tray".into(),
            callback: 1025,
            version: 4,
            tip: "Zażółć".into(),
            size: (2, 1),
            picture: vec![0, 1, 254, 255, 9, 8, 7, 6],
            answers: false,
        }
    }
    #[test]
    fn it_is_the_same_after_writing_and_reading() {
        let mut m = Memory::default();
        assert!(m.learn(icon("a", 1)) && m.learn(icon("a", 2)));
        assert_eq!(Memory::read(&m.write()), m);
        for bad in ["", "{", "[1]", "[{}]", r#"[{"key":{"exe":"a","uid":1,"guid":"x"}}]"#] {
            assert_eq!(Memory::read(bad), Memory::default(), "{bad}");
        }
        // One bad entry costs one entry.
        let half = m.write().replacen("\"size\":[2,1]", "\"size\":[2,4000000000]", 1);
        assert_eq!(Memory::read(&half).0, [icon("a", 2)]);
    }
    #[test]
    fn only_what_matters_is_written_at_once() {
        let mut m = Memory::default();
        m.learn(icon("a", 1));
        assert!(!m.learn(Known { tip: "new".into(), ..icon("a", 1) }));
        assert_eq!(m.0[0].tip, "new");
        assert!(m.learn(Known { callback: 7, ..icon("a", 1) }));
        assert!(!m.learn(Known { callback: 0, ..icon("b", 1) }), "nobody to tell about a click");
        assert!(!m.learn(Known { picture: vec![], ..icon("b", 1) }), "nothing to show");
        for i in 0..100 {
            m.learn(icon("many", i));
        }
        assert_eq!((m.0.len(), m.0[MOST - 1].key.uid), (MOST, 99));
    }
    #[test]
    fn another_number_does_not_make_two_of_it() {
        let mut m = Memory::default();
        m.learn(icon("a", 0));
        m.learn(icon("a", 7_536_741));
        m.learn(Known { tip: "another".into(), ..icon("a", 3) });
        assert_eq!(m.silent(&[]).map(|k| k.key.uid).collect::<Vec<_>>(), [7_536_741, 3]);
        assert_eq!(m.silent(&[icon("a", 0).key]).map(|k| k.key.uid).collect::<Vec<_>>(), [3], "it is there under its old number");
    }
    #[test]
    fn who_answers_is_not_spoken_for() {
        let mut m = Memory::default();
        m.learn(icon("deaf", 1));
        m.learn(icon("here", 1));
        m.learn(Known { answers: true, ..icon("polite", 1) });
        // Once it did, it does.
        m.learn(icon("polite", 1));
        let here = [icon("here", 1).key];
        assert_eq!(m.silent(&here).map(|k| k.key.exe.as_str()).collect::<Vec<_>>(), ["deaf"]);
        assert!(m.forget(&icon("deaf", 1).key) && !m.forget(&icon("deaf", 1).key));
        assert_eq!(m.silent(&here).count(), 0);
    }
}
