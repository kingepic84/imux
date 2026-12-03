//! A short, local tally of what tmux-style callers asked the server for and it does not take: a
//! command it does not have, a flag or an option it does not know. It is what turns "imux should
//! match tmux more" from a guess into a list: `imux doctor` shows the top of it.
//!
//! Only names are kept (`command frob`, `flag new-window -z`, `option allow-foo`), with how often,
//! when it last happened, and the program that was in front of the pane that asked. Never a
//! command's arguments, never a path. The file is `compat-gaps.tsv` in the state directory, at
//! most `MAX_ENTRIES` lines, and nothing leaves the machine: deleting it starts over.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// The most different gaps kept; a new one beyond it is not recorded.
pub const MAX_ENTRIES: usize = 200;
/// The file's name in the state directory.
pub const FILE: &str = "compat-gaps.tsv";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub count: u64,
    /// Seconds since 1970 of the last time.
    pub last: u64,
    /// The program in front of the pane that asked, or empty when the request came from outside.
    pub who: String,
}

#[derive(Debug, Default)]
pub struct Tally {
    entries: BTreeMap<String, Entry>,
}

/// What an error message of a command says about a gap, as the key it is kept under, or `None`
/// for any other error (a missing target, a usage line, a refusal).
pub fn classify(message: &str) -> Option<String> {
    let message = message.trim();
    if let Some(name) = message.strip_prefix("unknown command: ") {
        return shaped(name, 40).then(|| format!("command {name}"));
    }
    if let Some(name) = message.strip_prefix("unknown option: ") {
        return shaped(name, 64).then(|| format!("option {name}"));
    }
    // `new-window: unknown flag -z` and `refresh-client: unexpected argument -S`
    let (command, rest) = message.split_once(": ")?;
    let flag = rest.strip_prefix("unknown flag ").or_else(|| rest.strip_prefix("unexpected argument "))?;
    let letter = flag.strip_prefix('-')?.chars().next().filter(char::is_ascii_alphanumeric)?;
    shaped(command, 40).then(|| format!("flag {command} -{letter}"))
}

/// A name made of what names are made of, so a message with anything else in it is not kept.
fn shaped(name: &str, most: usize) -> bool {
    !name.is_empty() && name.len() <= most && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'@' | b'.'))
}

/// The program name kept for who asked: short and made of plain characters.
fn who_of(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).take(32).collect()
}

impl Tally {
    /// What the file at `path` holds; a file that is missing or has bad lines gives what could be read.
    pub fn load(path: &Path) -> Tally {
        let mut tally = Tally::default();
        let Ok(text) = std::fs::read_to_string(path) else { return tally };
        for line in text.lines().take(MAX_ENTRIES) {
            let mut parts = line.split('\t');
            let (Some(key), Some(count), Some(last)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let (Ok(count), Ok(last)) = (count.parse::<u64>(), last.parse::<u64>()) else { continue };
            if classify_key(key) {
                tally.entries.insert(key.to_string(), Entry { count, last, who: who_of(parts.next().unwrap_or("")) });
            }
        }
        tally
    }

    /// Count one more of `key`. True when it is a gap not seen before, which is what the file is
    /// rewritten for at once.
    pub fn record(&mut self, key: &str, who: &str, now: u64) -> bool {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.count += 1;
            entry.last = now;
            if !who.is_empty() {
                entry.who = who_of(who);
            }
            return false;
        }
        if self.entries.len() >= MAX_ENTRIES {
            return false;
        }
        self.entries.insert(key.to_string(), Entry { count: 1, last: now, who: who_of(who) });
        true
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text: String = self.entries.iter().map(|(k, e)| format!("{k}\t{}\t{}\t{}\n", e.count, e.last, e.who)).collect();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    /// The most often seen gaps, most first (equal counts by name).
    pub fn top(&self, n: usize) -> Vec<(&str, &Entry)> {
        let mut all: Vec<_> = self.entries.iter().map(|(k, e)| (k.as_str(), e)).collect();
        all.sort_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(b.0)));
        all.truncate(n);
        all
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Whether a key read from the file is one this module could have written.
fn classify_key(key: &str) -> bool {
    let mut words = key.split(' ');
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some("command" | "option"), Some(name), None, None) => shaped(name, 64),
        (Some("flag"), Some(command), Some(flag), None) => shaped(command, 40) && flag.len() == 2 && flag.starts_with('-'),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_command_flag_or_option_is_a_gap() {
        assert_eq!(classify("unknown command: frob").as_deref(), Some("command frob"));
        assert_eq!(classify("unknown option: allow-foo").as_deref(), Some("option allow-foo"));
        assert_eq!(classify("new-window: unknown flag -z").as_deref(), Some("flag new-window -z"));
        assert_eq!(classify("refresh-client: unexpected argument -Sx").as_deref(), Some("flag refresh-client -S"));
        for other in ["can't find session: x", "usage: select-layout [-En]", "refresh-client: unexpected argument word", "x: unknown flag -", "no client is attached", "unknown command: has space", "unknown command: "] {
            assert_eq!(classify(other), None, "{other}");
        }
    }

    #[test]
    fn counts_who_and_the_limit() {
        let mut t = Tally::default();
        assert!(t.record("command frob", "ranger", 10));
        assert!(!t.record("command frob", "", 20));
        assert!(t.record("flag a -b", "vim", 30));
        assert_eq!(t.top(1)[0], ("command frob", &Entry { count: 2, last: 20, who: "ranger".to_string() }));
        for i in 0..MAX_ENTRIES + 5 {
            t.record(&format!("command c{i}"), "", 1);
        }
        assert_eq!(t.len(), MAX_ENTRIES);
        assert!(!t.record("command one-too-many", "", 1) && t.len() == MAX_ENTRIES);
    }

    #[test]
    fn the_file_round_trips_and_ignores_what_it_did_not_write() {
        let dir = std::env::temp_dir().join(format!("imux-compatlog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(FILE);
        let mut t = Tally::default();
        t.record("command frob", "ranger", 7);
        t.record("flag new-window -z", "bash\tx", 8);
        t.save(&path).unwrap();
        let back = Tally::load(&path);
        assert_eq!(back.len(), 2);
        assert_eq!(back.top(5)[0].1.who, "ranger");
        std::fs::write(&path, "command ok\t1\t2\tw\nrm -rf /\t1\t1\t\nflag x\t1\t1\t\ncommand x y\t1\t1\t\nnot a line\n").unwrap();
        let back = Tally::load(&path);
        assert_eq!(back.len(), 1, "only the line this module could have written is read");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
