//! User settings, stored in settings.ini next to the program.

use common::ini::{self, Ini, color_text};
use common::lang;

pub const MAX_COLORS: usize = 8;
pub const MAX_SAVED: usize = 7;
/// Length of the name of a gradient in UTF-16 units.
pub const MAX_NAME: usize = 20;
pub const SIZE: (i32, i32) = (40, 150);
pub const DARK_BACKGROUND: i32 = 0x07060B;

/// How the colours of a part move.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flow {
    /// All colours are visible at once and move.
    Together,
    /// The whole part has one colour, colours replace each other.
    InTurn,
    /// Colours do not move.
    Still,
}

/// How the eye is drawn. Classic has its own code in eye.rs, the others are in art.rs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Classic,
    Realistic,
    Galaxy,
}

pub const FLOWS: [Flow; 3] = [Flow::Together, Flow::InTurn, Flow::Still];
const FLOW_NAMES: [&str; 3] = ["Together", "InTurn", "Still"];
pub const KINDS: [Kind; 3] = [Kind::Classic, Kind::Realistic, Kind::Galaxy];
const KIND_NAMES: [&str; 3] = ["Classic", "Realistic", "Galaxy"];
const KIND_KEYS: [&str; 3] = ["", "realistic.", "galaxy."];

/// Parts of the eye, each with its own colours. The order matches the modes in eye.rs.
pub const PARTS: usize = 4;
pub const IRIS: usize = 0;
pub const WHITE: usize = 1;
pub const LIDS: usize = 2;
pub const LASHES: usize = 3;
const PART_KEYS: [&str; PARTS] = ["iris", "white", "lids", "lashes"];

/// Colours of one part of the eye. It keeps both a colour and a gradient, so the user can switch between them.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub gradient: bool,
    /// The colour used when the gradient is off.
    pub solid: i32,
    pub flow: Flow,
    pub colors: Vec<i32>,
    /// 1..10
    pub speed: i32,
}

impl Style {
    fn plain(color: i32) -> Style {
        Style { gradient: false, solid: color, flow: Flow::Together, colors: vec![0x7A5CFF, 0x00B3FF, 0xFF3EAC], speed: 3 }
    }

    fn fixed(colors: &[i32]) -> Style {
        Style { gradient: true, solid: colors[colors.len() / 2], flow: Flow::Still, colors: colors.to_vec(), speed: 3 }
    }

    fn flowing(speed: i32, colors: &[i32]) -> Style {
        Style { gradient: true, solid: colors[1], flow: Flow::Together, colors: colors.to_vec(), speed }
    }

    /// The part has more than one colour.
    pub fn coloured(&self) -> bool {
        self.gradient && self.colors.len() > 1
    }

    /// There is something to animate: a single colour cannot flow.
    pub fn animated(&self) -> bool {
        self.coloured() && self.flow != Flow::Still
    }

    /// Seconds for a full loop of colours.
    pub fn period(&self) -> f64 {
        36.0 / (self.speed + 1) as f64
    }

    fn read(&mut self, ini: &Ini, prefix: &str) {
        if let Some(i) = ini.choice(&format!("{prefix}mode"), &FLOW_NAMES) {
            self.flow = FLOWS[i];
        }
        ini.signed(&format!("{prefix}speed"), 1, 10, &mut self.speed);
        let list = ini::colors(ini.get(&format!("{prefix}colors")).unwrap_or(""), MAX_COLORS);
        if !list.is_empty() {
            self.colors = list;
        }
    }
}

pub type Styles = [Style; PARTS];

/// Default colours of a look.
#[rustfmt::skip]
pub fn defaults(kind: Kind) -> Styles {
    match kind {
        Kind::Classic => [
            Style::flowing(3, &[0x00E5FF, 0x3A6EFF, 0x9646FF, 0xFF3EAC, 0xFFA43C, 0x5AFFAA]),
            Style::plain(0xD6DCEB),
            Style::plain(0xE2DCF4),
            Style::plain(0xE2DCF4),
        ],
        Kind::Realistic => [
            Style::fixed(&[0xF0DC92, 0xDDB55C, 0x55C6BE, 0x2B99A0, 0x10505E]),
            Style::fixed(&[0xA05A4E, 0x88A2B0, 0x94B0BE, 0x8CAAB8, 0x6F8A9A]),
            Style::fixed(&[0xBBA08A, 0x93827A, 0x7F8488, 0x6F8E9E, 0x5FA9B8]),
            Style::fixed(&[0x8C7466, 0x7E8890, 0x7FB4C2]),
        ],
        Kind::Galaxy => [
            Style::flowing(2, &[0xFFF3D2, 0xFF8AD6, 0x9A62FF, 0x3A7BFF, 0x2438B8]),
            Style::plain(0x7C8CFF),
            Style::fixed(&[0xE08AE8, 0x8E6CF0, 0x5C7CF0, 0x58C4F0]),
            Style::fixed(&[0xF0A8F0, 0xA89CFF, 0x8CE0FF]),
        ],
    }
}

/// A gradient the user has saved, with an optional name.
#[derive(Clone, PartialEq, Debug)]
pub struct Saved {
    pub colors: Vec<i32>,
    name: String,
}

impl Saved {
    pub fn new(name: &str, colors: Vec<i32>) -> Saved {
        let mut s = Saved { colors, name: String::new() };
        s.rename(name);
        s
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Line breaks and semicolons, which separate the values in settings.ini, become spaces.
    pub fn rename(&mut self, name: &str) {
        let mut units = 0;
        let clean: String = name.chars()
            .take_while(|c| {
                units += c.len_utf16();
                units <= MAX_NAME
            })
            .map(|c| if c.is_control() || matches!(c, ';' | '\u{2028}' | '\u{2029}') { ' ' } else { c })
            .collect();
        self.name = clean.trim().to_string();
    }
}

pub struct Settings {
    styles: [Styles; 3],
    pub kind: Kind,
    pub language: String,
    /// Colours and gradients the user has saved.
    pub my_colors: Vec<i32>,
    pub my_gradients: Vec<Saved>,
    // what the eye does by itself; `lively` is the main switch for the others
    pub lively: bool,
    pub blinks: bool,
    pub sleeps: bool,
    pub pupil: bool,
    pub around: bool,
    pub clicks: bool,
    /// 1..10
    pub blink_rate: i32,
    // the place on the screen: percent of the usual size, shift from the centre -100..100
    pub size: i32,
    pub shift_x: i32,
    pub shift_y: i32,
    pub background: i32,
}

impl Settings {
    pub fn new() -> Settings {
        let mut s = Settings {
            styles: KINDS.map(defaults),
            kind: Kind::Classic,
            language: lang::DEFAULT.to_string(),
            my_colors: Vec::new(),
            my_gradients: Vec::new(),
            lively: true,
            blinks: true,
            sleeps: true,
            pupil: true,
            around: true,
            clicks: false,
            blink_rate: 5,
            size: 0,
            shift_x: 0,
            shift_y: 0,
            background: 0,
        };
        s.reset_view();
        s
    }

    pub fn reset_life(&mut self) {
        (self.lively, self.blinks, self.sleeps, self.pupil, self.around) = (true, true, true, true, true);
        (self.clicks, self.blink_rate) = (false, 5);
    }

    pub fn reset_view(&mut self) {
        (self.size, self.shift_x, self.shift_y, self.background) = (100, 0, 0, DARK_BACKGROUND);
    }

    /// Default colours for the current look; the language and saved colours stay.
    pub fn reset_look(&mut self) {
        self.styles[self.kind as usize] = defaults(self.kind);
    }

    /// Parts of the current look; each look remembers its own colours.
    pub fn parts(&self) -> &Styles {
        &self.styles[self.kind as usize]
    }

    pub fn parts_mut(&mut self) -> &mut Styles {
        &mut self.styles[self.kind as usize]
    }

    pub fn load() -> Settings {
        Settings::read(ini::load(&ini::path()).map(|t| Ini::parse(&t)).as_ref())
    }

    /// Anything unknown or out of range is ignored, so a broken file gives the usual settings.
    pub fn read(file: Option<&Ini>) -> Settings {
        let mut s = Settings::new();
        let Some(ini) = file else { return s };
        if ini.get("colors").is_some() && ini.get("iris.colors").is_none() {
            s.read_old(ini);
            return s;
        }
        for (styles, kind) in s.styles.iter_mut().zip(KIND_KEYS) {
            for (style, part) in styles.iter_mut().zip(PART_KEYS) {
                let k = format!("{kind}{part}.");
                if let Some(v) = ini.get(&format!("{k}gradient")) {
                    style.gradient = v == "1";
                }
                ini.color(&format!("{k}solid"), &mut style.solid);
                style.read(ini, &k);
            }
        }
        if let Some(i) = ini.choice("look", &KIND_NAMES) {
            s.kind = KINDS[i];
        }
        if let Some(l) = ini.get("language").filter(|l| lang::exists(l)) {
            s.language = l.to_string();
        }
        for (key, switch) in [("lively", &mut s.lively), ("blink", &mut s.blinks), ("sleep", &mut s.sleeps), ("pupil", &mut s.pupil),
            ("around", &mut s.around), ("click", &mut s.clicks)]
        {
            ini.switch(key, switch);
        }
        ini.signed("blink.rate", 1, 10, &mut s.blink_rate);
        ini.signed("size", SIZE.0, SIZE.1, &mut s.size);
        ini.signed("x", -100, 100, &mut s.shift_x);
        ini.signed("y", -100, 100, &mut s.shift_y);
        ini.color("background", &mut s.background);
        s.my_colors = ini::colors(ini.get("my.colors").unwrap_or(""), MAX_SAVED);
        let mut names = ini.get("my.names").unwrap_or("").split(';');
        for list in ini.get("my.gradients").unwrap_or("").split(';').map(|g| ini::colors(g, MAX_COLORS)) {
            let name = names.next().unwrap_or("");
            if list.len() > 1 && s.my_gradients.len() < MAX_SAVED {
                s.my_gradients.push(Saved::new(name, list));
            }
        }
        s
    }

    /// File of version 1.0: iris colours plus one colour each for the white and the lids.
    fn read_old(&mut self, ini: &Ini) {
        let [iris, white, lids, lashes] = &mut self.styles[0];
        iris.read(ini, "");
        if let [only] = iris.colors[..] {
            (iris.gradient, iris.solid) = (false, only);
        }
        ini.color("white", &mut white.solid);
        ini.color("lids", &mut lids.solid);
        lashes.solid = lids.solid;
        if ini.get("whiteFlows") == Some("1") {
            *white = Style { gradient: iris.colors.len() > 1, solid: white.solid, ..iris.clone() };
        }
    }

    pub fn format(&self) -> String {
        let mut t = String::new();
        let mut line = |key: &str, value: &str| t += &format!("{key}={value}\r\n");
        let bit = |on: bool| if on { "1" } else { "0" };
        line("language", &self.language);
        line("look", KIND_NAMES[self.kind as usize]);
        line("lively", bit(self.lively));
        line("blink", bit(self.blinks));
        line("blink.rate", &self.blink_rate.to_string());
        line("sleep", bit(self.sleeps));
        line("pupil", bit(self.pupil));
        line("around", bit(self.around));
        line("click", bit(self.clicks));
        line("size", &self.size.to_string());
        line("x", &self.shift_x.to_string());
        line("y", &self.shift_y.to_string());
        line("background", &color_text(&[self.background]));
        for (styles, kind) in self.styles.iter().zip(KIND_KEYS) {
            for (style, part) in styles.iter().zip(PART_KEYS) {
                let k = format!("{kind}{part}.");
                line(&format!("{k}gradient"), bit(style.gradient));
                line(&format!("{k}solid"), &color_text(&[style.solid]));
                line(&format!("{k}mode"), FLOW_NAMES[style.flow as usize]);
                line(&format!("{k}colors"), &color_text(&style.colors));
                line(&format!("{k}speed"), &style.speed.to_string());
            }
        }
        line("my.colors", &color_text(&self.my_colors));
        let list = |f: &dyn Fn(&Saved) -> String| self.my_gradients.iter().map(f).collect::<Vec<_>>().join(";");
        line("my.gradients", &list(&|g| color_text(&g.colors)));
        line("my.names", &list(&|g| g.name.clone()));
        t
    }

    pub fn save(&self) -> std::io::Result<()> {
        ini::save(&ini::path(), &self.format())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Settings::new();
        (s.kind, s.shift_x, s.size, s.clicks) = (Kind::Galaxy, -40, 77, true);
        s.parts_mut()[LIDS] = Style { gradient: true, solid: 1, flow: Flow::InTurn, colors: vec![0, 0xFFFFFF], speed: 10 };
        s.my_gradients = vec![Saved::new("", vec![1, 2]), Saved::new(" a;b\n😀 ", vec![3, 4, 5])];
        assert_eq!(s.my_gradients[1].name(), "a b 😀");
        let text = s.format();
        assert_eq!(Settings::read(Some(&Ini::parse(&text))).format(), text);
    }

    #[test]
    fn junk() {
        let text = "iris.colors=zz\niris.speed=-7\nlook=3\nx=-500\ny=+5\nsize=1\nblink=yes\nbackground=1000000\n\
                    my.gradients=1;1,2;;3,4\nmy.names=one;two;three;four\nmy.colors=-1,2";
        let s = Settings::read(Some(&Ini::parse(text)));
        assert_eq!((s.kind, s.shift_x, s.shift_y, s.size, s.blinks, s.background), (Kind::Classic, -100, 5, 40, true, DARK_BACKGROUND));
        assert_eq!((s.parts()[IRIS].speed, s.parts()[IRIS].colors.len(), &s.my_colors[..]), (1, 6, &[2][..]));
        assert_eq!(s.my_gradients.iter().map(Saved::name).collect::<Vec<_>>(), ["two", "four"]);
        // half of an emoji is not kept
        assert_eq!(Saved::new("1234567890123456789😀5", vec![]).name(), "1234567890123456789");
    }

    #[test]
    fn version_one() {
        let s = Settings::read(Some(&Ini::parse("colors=FF0000,00FF00\nmode=InTurn\nspeed=8\nwhite=112233\nlids=445566\nwhiteFlows=1")));
        let [iris, white, lids, lashes] = s.parts();
        assert_eq!((iris.flow, iris.speed, white.gradient, &white.colors, white.solid), (Flow::InTurn, 8, true, &iris.colors, 0x112233));
        assert_eq!((lids.solid, lashes.solid, lids.gradient), (0x445566, 0x445566, false));
    }
}
