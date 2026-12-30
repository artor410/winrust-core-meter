//! The settings file, %APPDATA%\WinRust Core Meter\settings.ini. The menu changes a word in it, the user may as well.
use std::path::PathBuf;

const DEFAULT: &str = "\
# Core Meter: right-click the meter for a menu, or change a word here and save. It shows within a second.

# others, primary, all, or numbers: 1 is the main monitor, 2 and up the other ones from left to right (2 3 for two of them).
# The other monitors need a WinRust bar of their own. With one monitor, others is that one.
monitors = others

# right (beside the tray) or left (the left end of the bar)
side = right

# how far it stands from there, 0 to 2000
offset = 0

# what it shows, and how: off, graph, text or both
# The graph of cpu has a bar for each core, the others are one bar that fills up.
cpu = graph
ram = text
gpu = off
vram = off
disk = off

# the network speed, up and down: on or off
net = off

# the unit of the network speed: bytes (K and M are kilobytes and megabytes a second) or bits (kilobits and megabits)
unit = bytes

# the graph of cpu. each: a bar for each physical core, one: a single one for the whole processor
# auto: each, but one with more than 16 cores
cores = auto

# the graphics card for gpu and vram: 1 is the one with the most memory
card = 1

# the drive for disk: how busy the disk is that this drive is on
drive = C
";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Monitors {
    Others,
    All,
    These(u32), // a bit for each, the main one is bit 0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cores {
    Auto,
    Each,
    One,
}

/// How one of the values shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    Off,
    Graph,
    Text,
    Both,
}

impl Show {
    fn parse(word: &str, default: Show) -> Show {
        match word { "off" => Show::Off, "graph" => Show::Graph, "text" => Show::Text, "both" => Show::Both, _ => default }
    }

    pub fn is_on(self) -> bool {
        self != Show::Off
    }

    pub fn graph(self) -> bool {
        matches!(self, Show::Graph | Show::Both)
    }

    pub fn text(self) -> bool {
        matches!(self, Show::Text | Show::Both)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub monitors: Monitors,
    pub left: bool,
    pub offset: i32,
    pub cores: Cores,
    pub cpu: Show,
    pub ram: Show,
    pub gpu: Show,
    pub vram: Show,
    pub disk: Show,
    pub net: bool,
    pub bits: bool, // the network speed
    pub card: usize,
    pub drive: char,
}

impl Settings {
    /// Anything missing or misspelled counts as the default.
    pub fn parse(text: &str) -> Settings {
        let value = |key: &str| {
            let pair = |l: &str| l.split_once('=').map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_lowercase()));
            text.lines().filter_map(pair).find(|(k, _)| k == key).map_or(String::new(), |(_, v)| v)
        };
        let show = |key: &str, default| Show::parse(&value(key), default);
        Settings {
            monitors: monitors(&value("monitors")),
            left: value("side") == "left",
            offset: value("offset").parse().unwrap_or(0).clamp(0, 2000),
            cores: match value("cores").as_str() { "each" => Cores::Each, "one" => Cores::One, _ => Cores::Auto },
            cpu: show("cpu", Show::Graph),
            ram: show("ram", Show::Text),
            gpu: show("gpu", Show::Off),
            vram: show("vram", Show::Off),
            disk: show("disk", Show::Off),
            net: value("net") == "on",
            bits: value("unit") == "bits",
            card: value("card").parse().ok().filter(|&n| n > 0).unwrap_or(1),
            drive: value("drive").chars().next().filter(char::is_ascii_alphabetic).map_or('C', |c| c.to_ascii_uppercase()),
        }
    }

    pub fn read() -> Settings {
        Settings::parse(&file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
    }

    /// The values that have a graph, by their names in the file.
    pub fn values(&self) -> [(&'static str, Show); 5] {
        [("cpu", self.cpu), ("ram", self.ram), ("gpu", self.gpu), ("vram", self.vram), ("disk", self.disk)]
    }

    /// Whether bar `i` of `bars` gets the meter (0 is the main one). With no other monitor "others" is the main one: else the meter,
    /// and its menu, would be nowhere.
    pub fn wants(&self, i: usize, bars: usize) -> bool {
        match self.monitors { Monitors::All => true, Monitors::Others => i > 0 || bars == 1, Monitors::These(bits) => i < 32 && bits >> i & 1 == 1 }
    }
}

fn monitors(word: &str) -> Monitors {
    let numbers = word.split([' ', ',']).filter_map(|n| n.parse::<u32>().ok()).filter(|n| (1..=32).contains(n));
    match word {
        "all" => Monitors::All,
        "primary" => Monitors::These(1),
        _ => match numbers.fold(0, |bits, n| bits | 1 << (n - 1)) { 0 => Monitors::Others, bits => Monitors::These(bits) },
    }
}

pub fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("WinRust Core Meter").join("settings.ini"))
}

/// Writes the file with the defaults if there is none.
pub fn prepare() {
    if let Some(f) = file().filter(|f| !f.exists()) {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, DEFAULT.replace('\n', "\r\n"));
    }
}

/// Changes one value and leaves the rest of the file as it is.
pub fn set(key: &str, word: &str) -> std::io::Result<()> {
    prepare();
    let f = file().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::write(&f, with(&std::fs::read_to_string(&f)?, key, word))
}

fn with(text: &str, key: &str, word: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = text.lines().map(|l| match l.split_once('=') {
        Some((k, _)) if !found && k.trim().eq_ignore_ascii_case(key) => {
            found = true;
            format!("{key} = {word}")
        }
        _ => l.into(),
    }).collect();
    if !found { lines.push(format!("{key} = {word}")); }
    lines.join("\r\n") + "\r\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_stand_in_for_what_is_missing_or_wrong() {
        let default = Settings::parse("");
        assert!(default.monitors == Monitors::Others && default.cores == Cores::Auto && !default.left && default.offset == 0);
        assert_eq!([default.cpu, default.ram, default.gpu, default.vram, default.disk], [Show::Graph, Show::Text, Show::Off, Show::Off, Show::Off]);
        assert!(!default.net && Settings::parse("net = on").net);
        assert_eq!((default.card, default.drive), (1, 'C'));
        for text in [DEFAULT, "monitors = 0\nside\noffset = far\ncpu = ?\ngpu = ?\ncard = 0\ndrive = 7\ncores = 9"] { assert_eq!(Settings::parse(text), default); }
        let s = Settings::parse("Monitors=ALL\r\nside = left\r\noffset = 9999\r\nram = off\r\nGPU = Both\r\nunit = bits\r\ncard = 2\r\ndrive = d:");
        assert!(s.monitors == Monitors::All && s.left && s.bits && s.ram == Show::Off && s.gpu == Show::Both);
        assert_eq!((s.offset, s.card, s.drive), (2000, 2, 'D'));
    }

    #[test]
    fn monitors_choose_the_bars() {
        let on = |word: &str| [0, 1, 2].map(|i| Settings::parse(&format!("monitors = {word}")).wants(i, 3));
        assert_eq!(on("others"), [false, true, true]);
        assert_eq!(on("primary"), [true, false, false]);
        assert_eq!(on("all"), [true; 3]);
        assert_eq!(on("3"), [false, false, true]);
        assert!(Settings::parse("").wants(0, 1) && !Settings::parse("monitors = 2").wants(0, 1));
        assert_eq!([on("1 2"), on("1,2")], [[true, true, false]; 2]);
    }

    #[test]
    fn a_change_keeps_the_comments() {
        let text = with(DEFAULT, "side", "left");
        assert!(Settings::parse(&text).left);
        assert_eq!(text.lines().count(), DEFAULT.lines().count());
        assert!(text.contains("# right (beside the tray)"));
        assert_eq!(with("a = 1", "disk", "text"), "a = 1\r\ndisk = text\r\n");
    }
}
