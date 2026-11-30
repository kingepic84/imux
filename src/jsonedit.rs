//! Putting imux's hook entries into a JSON settings file (Claude Code's `settings.json`) without
//! rewriting the file: the text is read once, with the place of every value, and the changes are
//! made as splices of the original text, so the person's own entries, their order, their spacing and
//! their other settings stay exactly as they were. Nothing here writes a file; the caller writes
//! the result, after it was read back once more.
//!
//! The reader takes strict JSON only (no comments, no trailing commas) and gives up, with a
//! reason, on anything else, on a file larger than `MAX_BYTES`, and on nesting deeper than
//! `MAX_DEPTH`. A file it cannot read is never changed.

const MAX_BYTES: usize = 4 << 20;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Object(Vec<Member>),
    Array(Vec<Node>),
    Str(String),
    /// A number, `true`, `false`, or `null`: nothing here needs more than where it is.
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub value: Value,
    /// Byte range of the value in the text: `start` is its first byte and `end` the one after the last.
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub key: String,
    pub node: Node,
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
}

/// Read `text` as one JSON value.
pub fn parse(text: &str) -> Result<Node, String> {
    if text.len() > MAX_BYTES {
        return Err(format!("the file is larger than {MAX_BYTES} bytes"));
    }
    let mut r = Reader { text, bytes: text.as_bytes(), at: 0 };
    // a byte order mark is part of the file, not of the value
    if text.starts_with('\u{feff}') {
        r.at = '\u{feff}'.len_utf8();
    }
    r.skip_space();
    let node = r.value(0)?;
    r.skip_space();
    if r.at != r.bytes.len() {
        return Err(format!("unexpected text after the value at byte {}", r.at));
    }
    Ok(node)
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn fail<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what} at byte {}", self.at))
    }

    fn value(&mut self, depth: usize) -> Result<Node, String> {
        if depth > MAX_DEPTH {
            return self.fail("nesting is too deep");
        }
        let start = self.at;
        let value = match self.peek() {
            Some(b'{') => self.object(depth)?,
            Some(b'[') => self.array(depth)?,
            Some(b'"') => Value::Str(self.string()?),
            Some(b'-' | b'0'..=b'9') => {
                self.number()?;
                Value::Other
            }
            Some(b't') => self.literal("true")?,
            Some(b'f') => self.literal("false")?,
            Some(b'n') => self.literal("null")?,
            _ => return self.fail("a value was expected"),
        };
        Ok(Node { value, start, end: self.at })
    }

    fn literal(&mut self, word: &str) -> Result<Value, String> {
        if self.text[self.at..].starts_with(word) {
            self.at += word.len();
            Ok(Value::Other)
        } else {
            self.fail("a value was expected")
        }
    }

    fn number(&mut self) -> Result<(), String> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        let digits = |r: &mut Self| {
            let from = r.at;
            while matches!(r.peek(), Some(b'0'..=b'9')) {
                r.at += 1;
            }
            r.at > from
        };
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else if !digits(self) {
            return self.fail("a number was expected");
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if !digits(self) {
                return self.fail("digits were expected after the point");
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !digits(self) {
                return self.fail("digits were expected in the exponent");
            }
        }
        debug_assert!(self.at > start);
        Ok(())
    }

    fn string(&mut self) -> Result<String, String> {
        self.at += 1; // the opening quote
        let mut out = String::new();
        loop {
            let Some(c) = self.text[self.at..].chars().next() else { return self.fail("the string does not end") };
            match c {
                '"' => {
                    self.at += 1;
                    return Ok(out);
                }
                '\\' => {
                    self.at += 1;
                    let Some(e) = self.peek() else { return self.fail("the string does not end") };
                    self.at += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            let ch = if (0xd800..0xdc00).contains(&first) {
                                // a surrogate pair is one character
                                if self.text[self.at..].starts_with("\\u") {
                                    self.at += 2;
                                    let second = self.hex4()?;
                                    if !(0xdc00..0xe000).contains(&second) {
                                        return self.fail("a surrogate pair was expected");
                                    }
                                    char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00))
                                } else {
                                    return self.fail("a surrogate pair was expected");
                                }
                            } else {
                                char::from_u32(first)
                            };
                            match ch {
                                Some(ch) => out.push(ch),
                                None => return self.fail("not a character"),
                            }
                        }
                        _ => return self.fail("an unknown escape"),
                    }
                }
                c if (c as u32) < 0x20 => return self.fail("a control character in a string"),
                c => {
                    out.push(c);
                    self.at += c.len_utf8();
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.text.get(self.at..self.at + 4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
        let Some(digits) = digits else { return self.fail("four hexadecimal digits were expected") };
        self.at += 4;
        Ok(u32::from_str_radix(digits, 16).unwrap_or(0))
    }

    fn array(&mut self, depth: usize) -> Result<Value, String> {
        self.at += 1;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_space();
            items.push(self.value(depth + 1)?);
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                _ => return self.fail("a comma or the end of the array was expected"),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, String> {
        self.at += 1;
        let mut members = Vec::new();
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_space();
            if self.peek() != Some(b'"') {
                return self.fail("a key was expected");
            }
            let key = self.string()?;
            self.skip_space();
            if self.peek() != Some(b':') {
                return self.fail("a colon was expected");
            }
            self.at += 1;
            self.skip_space();
            let node = self.value(depth + 1)?;
            members.push(Member { key, node });
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Object(members));
                }
                _ => return self.fail("a comma or the end of the object was expected"),
            }
        }
    }
}

impl Node {
    pub fn members(&self) -> Option<&[Member]> {
        match &self.value {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }

    pub fn items(&self) -> Option<&[Node]> {
        match &self.value {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<&str> {
        match &self.value {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn member(&self, key: &str) -> Option<&Node> {
        self.members()?.iter().find(|m| m.key == key).map(|m| &m.node)
    }
}

/// A change to the text: the bytes `from..to` become `with`.
#[derive(Debug, Clone, PartialEq)]
pub struct Splice {
    pub from: usize,
    pub to: usize,
    pub with: String,
}

pub fn apply(text: &str, splice: &Splice) -> String {
    let mut out = String::with_capacity(text.len() + splice.with.len());
    out.push_str(&text[..splice.from]);
    out.push_str(&splice.with);
    out.push_str(&text[splice.to..]);
    out
}

/// The white space the line that holds byte `at` starts with.
fn indent_at(text: &str, at: usize) -> String {
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    text[line_start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

/// The text a person's file already uses for one more level of nesting: a tab when the file indents
/// with tabs, else two spaces.
fn step_of(text: &str) -> &'static str {
    if text.lines().any(|l| l.starts_with('\t')) { "\t" } else { "  " }
}

/// The splice that adds `item` (already written out, its first line not indented) as the last element
/// of the array or the last member of the object `container` (given its byte range and the byte
/// ranges of what it holds now).
fn append_element(text: &str, container: (usize, usize), spans: &[(usize, usize)], item: &str) -> Splice {
    let base = indent_at(text, container.0);
    let step = step_of(text);
    match spans.last() {
        Some(&(_, last_end)) => {
            let multiline = text[container.0..spans[0].0].contains('\n');
            if multiline {
                let child = indent_at(text, spans[0].0);
                let child = if child.is_empty() { format!("{base}{step}") } else { child };
                Splice { from: last_end, to: last_end, with: format!(",\n{child}{}", reindent(item, &child)) }
            } else {
                Splice { from: last_end, to: last_end, with: format!(", {}", compact(item)) }
            }
        }
        _ => {
            // nothing in it yet: the inside is replaced by the item on a line of its own
            let child = format!("{base}{step}");
            Splice { from: container.0 + 1, to: container.1 - 1, with: format!("\n{child}{}\n{base}", reindent(item, &child)) }
        }
    }
}

/// `item` written on several lines relative to column 0, moved to `indent`.
fn reindent(item: &str, indent: &str) -> String {
    let mut lines = item.lines();
    let mut out = lines.next().unwrap_or("").to_string();
    for line in lines {
        out.push('\n');
        if !line.is_empty() {
            out.push_str(indent);
        }
        out.push_str(line);
    }
    out
}

/// `item` on one line, for an array that is written on one line.
fn compact(item: &str) -> String {
    item.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

/// What `allow` found.
#[derive(Debug, PartialEq, Eq)]
pub enum Allow {
    /// The text with the rule added.
    Added(String),
    /// A rule there allows it already.
    Already,
    /// A rule under `permissions.deny` or `permissions.ask` (named) speaks for it.
    Kept(&'static str),
}

/// `text` (a Claude Code `settings.json`) with `rule` in `permissions.allow`, every other byte as it
/// was. Nothing is added when one of the rules `covering` it (`rule` among them) is there already,
/// or when the person has one under `deny` or `ask`: those are theirs to decide. An error says why
/// the file could not be changed.
pub fn allow(text: &str, rule: &str, covering: &[&str]) -> Result<Allow, String> {
    let root = parse_root(text)?;
    let quoted = crate::errcode::json_string(rule);
    let list = format!("[\n{}{quoted}\n]", step_of(text));
    let splice = match root.member("permissions") {
        None => {
            let member = format!("\"permissions\": {{\n{0}\"allow\": {1}\n}}", step_of(text), reindent(&list, step_of(text)));
            let members = root.members().unwrap_or(&[]);
            append_element(text, (root.start, root.end), &spans_of_members(text, members), &member)
        }
        Some(permissions) => {
            let Some(members) = permissions.members() else { return Err("\"permissions\" is not an object".to_string()) };
            let holds = |name: &str| permissions.member(name).and_then(Node::items).is_some_and(|items| items.iter().any(|i| i.str().is_some_and(|s| covering.contains(&s))));
            if let Some(name) = ["deny", "ask"].into_iter().find(|name| holds(name)) {
                return Ok(Allow::Kept(name));
            }
            if holds("allow") {
                return Ok(Allow::Already);
            }
            match permissions.member("allow") {
                None => append_element(text, (permissions.start, permissions.end), &spans_of_members(text, members), &format!("\"allow\": {list}")),
                Some(allowed) => {
                    let Some(items) = allowed.items() else { return Err("\"permissions.allow\" is not a list".to_string()) };
                    append_element(text, (allowed.start, allowed.end), &spans_of_items(items), &quoted)
                }
            }
        }
    };
    let changed = apply(text, &splice);
    let again = parse_root(&changed).map_err(|e| format!("the result would not read back ({e})"))?;
    let there = again.member("permissions").and_then(|p| p.member("allow")).and_then(Node::items).is_some_and(|items| items.iter().any(|i| i.str() == Some(rule)));
    if !there {
        return Err("the result would not hold the rule".to_string());
    }
    Ok(Allow::Added(changed))
}

/// The splice that removes element `index` of the array or the member `index` of the object that
/// holds `spans` (the byte ranges of its elements), with the comma that belongs to it.
pub fn remove_element(spans: &[(usize, usize)], index: usize) -> Splice {
    let (start, end) = spans[index];
    if let Some(&(next, _)) = spans.get(index + 1) {
        // everything up to the next element: this one, its comma, and the space before the next
        Splice { from: start, to: next, with: String::new() }
    } else if index > 0 {
        // the last of several: the comma before it goes too
        Splice { from: spans[index - 1].1, to: end, with: String::new() }
    } else {
        Splice { from: start, to: end, with: String::new() }
    }
}

pub fn spans_of_items(items: &[Node]) -> Vec<(usize, usize)> {
    items.iter().map(|n| (n.start, n.end)).collect()
}

/// The start of a member is where its key begins, found going back from its value: the key, a
/// colon, and the white space between. A member's range is that start up to the end of its value.
pub fn spans_of_members(text: &str, members: &[Member]) -> Vec<(usize, usize)> {
    members
        .iter()
        .map(|m| {
            let before = &text[..m.node.start];
            let colon = before.trim_end().len().saturating_sub(1); // the colon
            let key_end = before[..colon].trim_end().len(); // just after the closing quote
            // back over the key's string to its opening quote
            let mut at = key_end.saturating_sub(1);
            let b = text.as_bytes();
            while at > 0 {
                at -= 1;
                if b[at] == b'"' {
                    // an escaped quote has an odd number of backslashes before it
                    let slashes = b[..at].iter().rev().take_while(|c| **c == b'\\').count();
                    if slashes % 2 == 0 {
                        break;
                    }
                }
            }
            (at, m.node.end)
        })
        .collect()
}

/// What `remove_hooks` did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub text: String,
    /// How many hooks were taken out.
    pub hooks: usize,
}

/// `text` (a Claude Code `settings.json`) without the hooks of `events` whose command `is_ours`
/// says is imux's, every other byte as it was. A group left without a hook goes, an event left
/// without a group goes, and so does `hooks` when no event is left: only what this emptied. An
/// error says why the file could not be changed, and nothing is changed then.
pub fn remove_hooks(text: &str, events: &[&str], is_ours: &dyn Fn(&str) -> bool) -> Result<Removed, String> {
    let mut removed = Removed { text: text.to_string(), hooks: 0 };
    parse_root(&removed.text)?;
    // one at a time, each change read back before the next
    for _ in 0..200 {
        let root = parse_root(&removed.text).map_err(|e| format!("the result would not read back ({e})"))?;
        let Some((splice, hooks)) = next_hook(&removed.text, &root, events, is_ours) else { break };
        removed.text = apply(&removed.text, &splice);
        removed.hooks += hooks;
    }
    parse_root(&removed.text).map_err(|e| format!("the result would not read back ({e})"))?;
    Ok(removed)
}

fn parse_root(text: &str) -> Result<Node, String> {
    let root = parse(text)?;
    if root.members().is_none() {
        return Err("the file is not a JSON object".to_string());
    }
    Ok(root)
}

/// The splice that takes member `index` out of `object`; its only member leaves `{}`.
fn without_member(text: &str, object: &Node, index: usize) -> Splice {
    match object.members() {
        Some(members) if members.len() > 1 => remove_element(&spans_of_members(text, members), index),
        _ => Splice { from: object.start, to: object.end, with: "{}".to_string() },
    }
}

/// The splice that takes out the next hook of imux's in `events`, if any, and how many hooks that
/// is: the one hook, or its group when the group holds nothing else, or the group's event when the
/// event holds no other group.
fn next_hook(text: &str, root: &Node, events: &[&str], is_ours: &dyn Fn(&str) -> bool) -> Option<(Splice, usize)> {
    let hooks = root.member("hooks")?;
    let members = hooks.members()?;
    for (at, event) in members.iter().enumerate() {
        if !events.contains(&event.key.as_str()) {
            continue;
        }
        let Some(groups) = event.node.items() else { continue };
        for (gi, group) in groups.iter().enumerate() {
            let Some(commands) = group.member("hooks").and_then(Node::items) else { continue };
            let ours: Vec<usize> = commands
                .iter()
                .enumerate()
                .filter(|(_, c)| c.member("command").and_then(Node::str).is_some_and(is_ours))
                .map(|(i, _)| i)
                .collect();
            let Some(&first) = ours.first() else { continue };
            if ours.len() < commands.len() {
                return Some((remove_element(&spans_of_items(commands), first), 1));
            }
            let splice = if groups.len() > 1 {
                remove_element(&spans_of_items(groups), gi)
            } else if members.len() > 1 {
                without_member(text, hooks, at)
            } else {
                let at = root.members()?.iter().position(|m| m.key == "hooks")?;
                without_member(text, root, at)
            };
            return Some((splice, ours.len()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{HOOK_EVENTS, is_imux_hook};

    const SCRIPT: &str = "/home/me/.claude/imux-claude-hook.sh";

    fn without(text: &str) -> Result<Removed, String> {
        remove_hooks(text, &HOOK_EVENTS, &|command| is_imux_hook(command, std::path::Path::new(SCRIPT)))
    }

    /// The settings with imux's hooks taken out, which reads back.
    fn cleaned(text: &str) -> Removed {
        let removed = without(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        parse(&removed.text).unwrap_or_else(|e| panic!("does not read back: {e}\n{}", removed.text));
        removed
    }

    /// A hook entry that runs `command` (which needs no escaping).
    fn entry(command: &str) -> String {
        format!("{{ \"type\": \"command\", \"command\": \"{command}\" }}")
    }

    #[test]
    fn the_reader_takes_json_and_says_where_every_value_is() {
        let text = " {\"a\": [1, -2.5e+3, true, null, \"x\\ny\\u00e9\\ud83d\\ude00\"], \"b\": {\"c\": {}}} ";
        let root = parse(text).unwrap();
        assert_eq!((root.start, root.end), (1, text.len() - 1));
        let a = root.member("a").unwrap();
        assert_eq!(&text[a.start..a.end], "[1, -2.5e+3, true, null, \"x\\ny\\u00e9\\ud83d\\ude00\"]");
        assert_eq!(a.items().unwrap()[4].str(), Some("x\ny\u{e9}\u{1f600}"));
        assert!(root.member("b").and_then(|b| b.member("c")).is_some());
        assert!(parse("\u{feff}{}").is_ok(), "a byte order mark is allowed");
    }

    #[test]
    fn the_reader_refuses_what_is_not_strict_json_and_says_why() {
        for bad in [
            "", "{", "{\"a\":}", "{\"a\" 1}", "{\"a\":1,}", "[1,]", "[1 2]", "{'a':1}", "// c\n{}", "{} {}", "{\"a\":01}", "{\"a\":1.}", "{\"a\":\"\\q\"}",
            "{\"a\":\"\\ud800\"}", "{\"a\":\"line\nbreak\"}", "nul", "-", "[", "\"open", "{\"a\":tru}",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} should not read");
        }
        assert!(parse(&"[".repeat(MAX_DEPTH + 2)).is_err(), "too deep");
        assert!(parse(&format!("[{}]", "0,".repeat(10) + "0")).is_ok());
        assert!(parse(&" ".repeat(MAX_BYTES + 1)).is_err(), "too large");
    }

    #[test]
    fn a_rule_is_added_to_the_allowed_ones_and_everything_else_stays() {
        let rule = "mcp__x__close";
        let covering = [rule, "mcp__x__*"];
        let added = |text: &str| match allow(text, rule, &covering).unwrap() {
            Allow::Added(changed) => {
                assert_eq!(allow(&changed, rule, &covering), Ok(Allow::Already), "a second time adds nothing: {changed}");
                changed
            }
            other => panic!("{other:?} for {text}"),
        };
        assert_eq!(added("{}"), "{\n  \"permissions\": {\n    \"allow\": [\n      \"mcp__x__close\"\n    ]\n  }\n}");
        assert_eq!(added("{\n  \"model\": \"x\"\n}\n"), "{\n  \"model\": \"x\",\n  \"permissions\": {\n    \"allow\": [\n      \"mcp__x__close\"\n    ]\n  }\n}\n");
        assert_eq!(added("{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(ls)\"\n    ]\n  }\n}\n"), "{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(ls)\",\n      \"mcp__x__close\"\n    ]\n  }\n}\n");
        assert_eq!(added("{\"permissions\":{\"allow\":[\"Bash(ls)\"]}}"), "{\"permissions\":{\"allow\":[\"Bash(ls)\", \"mcp__x__close\"]}}");
        assert_eq!(added("{\"permissions\":{\"deny\":[\"Bash(rm)\"]}}"), "{\"permissions\":{\"deny\":[\"Bash(rm)\"], \"allow\": [ \"mcp__x__close\" ]}}");
        for text in ["{\"permissions\":{}}", "{\"permissions\":{\"allow\":[]}}", "{\n\t\"a\": 1\n}\n", "\u{feff}{\r\n  \"a\": 1\r\n}\r\n"] {
            added(text);
        }
    }

    #[test]
    fn a_rule_the_person_has_spoken_on_is_not_added() {
        let rule = "mcp__x__close";
        let covering = [rule, "mcp__x__*"];
        for (text, found) in [
            ("{\"permissions\":{\"allow\":[\"mcp__x__*\"]}}", Allow::Already),
            ("{\"permissions\":{\"deny\":[\"mcp__x__close\"]}}", Allow::Kept("deny")),
            ("{\"permissions\":{\"ask\":[\"mcp__x__*\"],\"allow\":[\"mcp__x__close\"]}}", Allow::Kept("ask")),
        ] {
            assert_eq!(allow(text, rule, &covering), Ok(found), "{text}");
        }
        for (text, why) in [("[]", "not a JSON object"), ("// c\n{}", "byte"), ("{\"permissions\":1}", "not an object"), ("{\"permissions\":{\"allow\":{}}}", "not a list")] {
            let e = allow(text, rule, &covering).unwrap_err();
            assert!(e.contains(why), "{text}: {e}");
        }
    }

    #[test]
    fn a_file_without_hooks_of_imux_is_left_byte_for_byte() {
        for text in ["{}", "{\"hooks\":{}}", "{\n  \"permissions\": { \"allow\": [\"Bash(ls)\"] },\n  \"env\": {\"A\": \"1\"}\n}\n", "{\"hooks\":{\"SessionStart\":[],\"UserPromptSubmit\":[{\"hooks\":[]}]}}"] {
            assert_eq!(cleaned(text), Removed { text: text.to_string(), hooks: 0 });
        }
    }

    #[test]
    fn hooks_of_the_person_stay_when_the_one_of_imux_goes() {
        let mine = "{ \"matcher\": \"Bash\", \"hooks\": [{ \"type\": \"command\", \"command\": \"echo mine\" }] }";
        let ours = format!("{{ \"hooks\": [{}] }}", entry(&format!("sh {SCRIPT} session")));
        let text = format!("{{\n  \"hooks\": {{\n    \"PreToolUse\": [\n      {mine}\n    ],\n    \"SessionStart\": [\n      {mine},\n      {ours}\n    ]\n  }}\n}}\n");
        let m = cleaned(&text);
        assert_eq!(m.hooks, 1);
        assert_eq!(m.text, format!("{{\n  \"hooks\": {{\n    \"PreToolUse\": [\n      {mine}\n    ],\n    \"SessionStart\": [\n      {mine}\n    ]\n  }}\n}}\n"));
        // imux's hooks on events it never used are not looked at
        let elsewhere = format!("{{\"hooks\":{{\"Stop\":[{ours}]}}}}");
        assert_eq!(cleaned(&elsewhere).text, elsewhere);
    }

    /// What imux 0.2.0 to 0.3.1 wrote: the script named as `sh ~/...`, next to a hook of the
    /// person's own that also starts with `~/`.
    const TILDE_FILE: &str = "{\n  \"model\": \"x\",\n  \"hooks\": {\n    \"SessionStart\": [\n      { \"hooks\": [\n        { \"type\": \"command\", \"command\": \"sh ~/bin/mine.sh start\" },\n        { \"type\": \"command\", \"command\": \"sh ~/.claude/imux-claude-hook.sh session\" },\n        { \"type\": \"command\", \"command\": \"sh ~/.claude/imux-claude-hook.sh resume\" }\n      ] }\n    ],\n    \"UserPromptSubmit\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"sh ~/.claude/imux-claude-hook.sh session\" }] }\n    ]\n  }\n}\n";

    #[test]
    fn a_second_run_changes_nothing() {
        let once = cleaned(TILDE_FILE);
        assert_eq!(cleaned(&once.text), Removed { text: once.text.clone(), hooks: 0 });
    }

    #[test]
    fn entries_that_name_the_script_with_a_tilde_or_by_its_whole_path_are_taken_out() {
        let whole = TILDE_FILE.replace("sh ~/.claude/", "sh /home/me/.claude/");
        for text in [TILDE_FILE, whole.as_str()] {
            let m = cleaned(text);
            assert_eq!(m.hooks, 3, "{text}");
            assert_eq!(m.text, "{\n  \"model\": \"x\",\n  \"hooks\": {\n    \"SessionStart\": [\n      { \"hooks\": [\n        { \"type\": \"command\", \"command\": \"sh ~/bin/mine.sh start\" }\n      ] }\n    ]\n  }\n}\n", "the person's own hook is kept, tilde and all, and the emptied event goes");
        }
    }

    #[test]
    fn an_entry_that_names_the_script_some_other_way_is_left_alone() {
        // the person's own copy, by another interpreter or path
        let mine = "{\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"bash /srv/tools/imux-claude-hook.sh session\"},{\"type\":\"command\",\"command\":\"bash $HOME/x/imux-claude-hook.sh resume\"}]}],\"UserPromptSubmit\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"sh \\\"/opt/my claude/imux-claude-hook.sh\\\" session\"}]}]}}";
        assert_eq!(cleaned(mine), Removed { text: mine.to_string(), hooks: 0 });
    }

    #[test]
    fn the_old_hooks_of_imux_are_taken_out_and_nothing_else() {
        let old_name = "{ \"type\": \"command\", \"command\": \"imux agent name \\\"${IMUX_PANE_ID#%}\\\" x\" }";
        let old_report = entry("imux pane report-agent --source claude-hook --agent claude-code --state idle -- claude --resume x");
        let other = entry("echo keep");
        // a group of only old hooks goes whole; one that also holds another hook loses only the old one
        let text = format!(
            "{{\n  \"hooks\": {{\n    \"SessionStart\": [\n      {{ \"hooks\": [{old_name}, {old_report}] }},\n      {{ \"hooks\": [{other}, {old_name}] }}\n    ],\n    \"UserPromptSubmit\": [\n      {{ \"hooks\": [{old_name}] }}\n    ]\n  }}\n}}\n"
        );
        let m = cleaned(&text);
        assert_eq!(m.hooks, 4);
        assert_eq!(m.text, format!("{{\n  \"hooks\": {{\n    \"SessionStart\": [\n      {{ \"hooks\": [{other}] }}\n    ]\n  }}\n}}\n"));
        // also the script of the first instructions
        let m = cleaned("{\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"sh ~/.claude/imux-agent-name.sh\"}]}]}}");
        assert_eq!(m, Removed { text: "{}".to_string(), hooks: 1 });
    }

    #[test]
    fn a_hook_that_only_looks_like_one_of_imux_is_not_taken_out() {
        let text = "{\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"echo imux is nice\"},{\"type\":\"command\",\"command\":\"my-imux-notes\"}]}]}}";
        assert_eq!(cleaned(text), Removed { text: text.to_string(), hooks: 0 });
    }

    #[test]
    fn spacing_styles_stay_valid_and_only_what_was_emptied_goes() {
        let ours = format!("{{\"hooks\":[{}]}}", entry(&format!("sh {SCRIPT} resume")));
        // tabs
        assert_eq!(cleaned(&format!("{{\n\t\"a\": 1,\n\t\"hooks\": {{\n\t\t\"SessionStart\": [{ours}]\n\t}}\n}}\n")).text, "{\n\t\"a\": 1\n}\n");
        // windows line endings and a byte order mark
        let m = cleaned(&format!("\u{feff}{{\r\n  \"hooks\": {{\"SessionStart\": [{ours}]}},\r\n  \"a\": 1\r\n}}\r\n"));
        assert_eq!(m.text, "\u{feff}{\r\n  \"a\": 1\r\n}\r\n");
        // an event that was empty before is the person's, and holds "hooks" in place
        let m = cleaned(&format!("{{\"hooks\":{{\"UserPromptSubmit\":[],\"SessionStart\":[{ours}]}}}}"));
        assert_eq!(m.text, "{\"hooks\":{\"UserPromptSubmit\":[]}}");
        // a key with an escaped quote in it before the member that goes
        let m = cleaned(&format!("{{\"we\\\"ird\": {{\"x\": [1,2]}}, \"hooks\": {{\"SessionStart\": [{ours}]}}}}"));
        assert_eq!(m.text, "{\"we\\\"ird\": {\"x\": [1,2]}}");
    }

    #[test]
    fn a_file_that_cannot_be_read_safely_is_refused_with_a_reason() {
        for (text, why) in [("[]", "not a JSON object"), ("{\"a\": 1,}", "byte"), ("// comment\n{}", "byte"), ("{\"hooks\": ", "byte")] {
            let e = without(text).unwrap_err();
            assert!(e.contains(why), "{text:?}: {e}");
        }
        // shapes imux never wrote hold nothing of its to take out
        for text in ["{\"hooks\": []}", "{\"hooks\": {\"SessionStart\": {}}}", "{\"hooks\": {\"SessionStart\": [1, {\"hooks\": 2}]}}"] {
            assert_eq!(cleaned(text).text, text);
        }
    }

    #[test]
    fn whatever_is_in_the_file_the_result_reads_back_with_the_same_other_members() {
        let samples = [
            "{}",
            "{\n}",
            "{\"x\": [1, {\"y\": null}], \"hooks\": {\"A\": [{\"hooks\": []}], \"SessionStart\": [1, 2]}}",
            "{\n  \"hooks\": {\n    \"UserPromptSubmit\": [\n      {\"hooks\": [{\"command\": \"imux agent name 1 x\"}]}\n    ]\n  },\n  \"model\": \"sonnet\"\n}\n",
            "{\"a\":\"b\",\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"command\":\"imux agent name 1\"},{\"command\":\"imux agent name 2\"},{\"command\":\"imux agent name 3\"}]}]},\"c\":[true]}",
        ];
        for text in samples {
            let before = parse(text).unwrap();
            let m = cleaned(text);
            assert!(!m.text.contains("imux agent name"), "{}", m.text);
            let after = parse(&m.text).unwrap();
            for member in before.members().unwrap().iter().filter(|m| m.key != "hooks") {
                let again = after.member(&member.key).unwrap_or_else(|| panic!("{} is gone from\n{}", member.key, m.text));
                assert_eq!(&text[member.node.start..member.node.end], &m.text[again.start..again.end], "{}", member.key);
            }
        }
    }
}
