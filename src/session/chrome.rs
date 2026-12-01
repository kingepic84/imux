//! What an agent's program draws around its output: for Claude Code, the input box with its status
//! lines and footer at the bottom, and the spinner or the "done" line above it. The agent panel's
//! preview and the tools of `imux mcp` leave it out, so that what the agent said is what is seen.
//! This only chooses which lines to show: imux still learns an agent's state from its reports and
//! never from the screen.
//!
//! The text is untrusted data from a pane. Nothing here acts on it; a line is kept or left out.

/// The lines of an agent's screen that are its output.
#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    pub lines: Vec<String>,
    /// What the input box holds, when it holds more than the program's own hint: text typed and
    /// not sent (or a suggestion the program shows there).
    pub input: Option<String>,
}

/// Whether the program that reports as `app` draws the screen these rules are for.
pub fn is_claude(app: Option<&str>) -> bool {
    app.is_some_and(|a| a.starts_with("claude"))
}

/// Claude Code's own name, which it shows as the title while the session has neither a name nor a
/// topic.
const OWN_TITLE: &str = "Claude Code";

/// A title without the sign of the spinner, when the program puts one before it.
fn unsigned(title: &str) -> &str {
    let text = title.trim();
    let mut chars = text.chars();
    if chars.next().is_some_and(|c| "·✢✣✤✥✦✧✳✶✷✸✹✺✻✼✽*∗".contains(c) || ('\u{2800}'..='\u{28ff}').contains(&c)) && chars.as_str().starts_with(' ') {
        return chars.as_str().trim_start();
    }
    text
}

/// The session name in a terminal title Claude Code set: the name given with `/rename` or
/// `--name`, or else the topic Claude Code gave the session itself. `None` for an empty title and
/// for the program's own name.
pub fn session_title(title: &str) -> Option<&str> {
    Some(unsigned(title)).filter(|text| !text.is_empty() && *text != OWN_TITLE)
}

/// Whether the title says that the session has no name: the program's own name. (An empty title says
/// nothing; the program sets one when it ends.)
pub fn says_unnamed(title: &str) -> bool {
    unsigned(title) == OWN_TITLE
}

/// A line across the screen, which may hold a title (`──── name ─`).
fn is_rule(line: &str) -> bool {
    let line = line.trim_end();
    line.starts_with("──") && line.ends_with('─') && line.chars().count() >= 10
}

/// The first line of the input box: the prompt sign at the left edge (`!` in shell mode).
fn is_prompt(line: &str) -> bool {
    line.strip_prefix('❯').or_else(|| line.strip_prefix('!')).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\u{a0}']))
}

/// Whether the line starts with one of the signs the spinner turns through.
fn has_spinner_sign(line: &str) -> bool {
    let mut chars = line.chars();
    chars.next().is_some_and(|c| "·✢✣✤✥✦✧✳✶✷✸✹✺✻✼✽*∗+".contains(c)) && chars.next() == Some(' ')
}

/// The line a turn leaves when it is over: `✻ Baked for 3s · done 5:35 PM`. The time ends the line
/// or is followed by more of the same (`2m 3s`, `· done`).
fn is_summary(line: &str) -> bool {
    has_spinner_sign(line)
        && line.split_once(" for ").is_some_and(|(_, after)| {
            let digits = after.chars().take_while(char::is_ascii_digit).count();
            let mut rest = after[digits..].chars();
            let unit = digits > 0 && rest.next().is_some_and(|c| "smh".contains(c));
            let then = rest.as_str().trim_start();
            unit && (then.is_empty() || then.starts_with('·') || then.starts_with(|c: char| c.is_ascii_digit()))
        })
}

/// The line that turns while the agent works (`✻ Pondering…`), or the one it leaves when done.
fn is_spinner(line: &str) -> bool {
    (has_spinner_sign(line) && line.contains('…')) || is_summary(line)
}

/// A note the program puts at the right edge, above its input box.
fn is_aside(line: &str) -> bool {
    line.chars().take_while(|c| *c == ' ').count() >= 20 && !line.trim().is_empty()
}

/// Where the input box is: the index of the line above it and of the line under it. The last one on
/// the screen; a screen without a whole box (a dialog, a shell) has none.
fn input_box(lines: &[&str]) -> Option<(usize, usize)> {
    (0..lines.len()).rev().filter(|&top| is_rule(lines[top]) && lines.get(top + 1).is_some_and(|l| is_prompt(l))).find_map(|top| {
        let under = lines.iter().enumerate().skip(top + 2).find(|(_, l)| is_rule(l))?.0;
        Some((top, under))
    })
}

/// Where the output ends above the box that starts at `top`: before the notes at the right edge,
/// and before the spinner with the indented lines (tips, a task list) that belong to it.
fn end_of_output(lines: &[&str], top: usize) -> usize {
    let mut end = top;
    while end > 0 && (lines[end - 1].trim().is_empty() || is_aside(lines[end - 1])) {
        end -= 1;
    }
    let mut at = end;
    while at > 0 {
        let line = lines[at - 1];
        if is_spinner(line) {
            return at - 1;
        }
        if !(line.starts_with(' ') || line.trim().is_empty()) {
            break;
        }
        at -= 1;
    }
    end
}

/// The last `n` lines of an output, without empty ones at the start of them.
pub fn last(mut lines: Vec<String>, n: usize) -> Vec<String> {
    let mut from = lines.len().saturating_sub(n);
    while lines.get(from).is_some_and(String::is_empty) {
        from += 1;
    }
    lines.split_off(from)
}

/// The output on a screen of Claude Code: without the input box and what is under it, the spinner
/// above it, and the lines that earlier turns left when they ended. A screen without its input box
/// keeps the rest: a permission dialog is what the agent is showing. Runs of empty lines become
/// one, and the empty lines at the end go.
pub fn output(lines: &[&str]) -> Output {
    let found = input_box(lines);
    let end = found.map_or(lines.len(), |(top, _)| end_of_output(lines, top));
    let input = found.and_then(|(top, under)| {
        let held: Vec<&str> = lines[top + 1..under].iter().map(|l| l.trim_start_matches(['❯', '!']).trim()).filter(|l| !l.is_empty()).collect();
        let held = held.join("\n");
        (!held.is_empty() && !held.starts_with("Try \"")).then_some(held)
    });
    let mut kept: Vec<String> = Vec::with_capacity(end);
    for line in lines[..end].iter().filter(|l| !is_summary(l)) {
        let line = line.trim_end();
        if !(line.is_empty() && kept.last().is_none_or(String::is_empty)) {
            kept.push(line.to_string());
        }
    }
    while kept.last().is_some_and(String::is_empty) {
        kept.pop();
    }
    Output { lines: kept, input }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(screen: &str) -> Output {
        output(&screen.lines().collect::<Vec<_>>())
    }

    fn text(screen: &str) -> String {
        of(screen).lines.join("\n")
    }

    /// Nothing of the box, the status lines, the footer or the spinner.
    fn bare(shown: &str) {
        for chrome in ["──────", "user@host", "mode on", "shift+tab", "esc to interrupt", "/effort", "Tip:", " done "] {
            assert!(!shown.contains(chrome), "{chrome:?} is left in:\n{shown}");
        }
    }

    macro_rules! screen {
        ($name:literal) => {
            include_str!(concat!("../../tests/fixtures/claude_screens/", $name, ".txt"))
        };
    }

    #[test]
    fn a_reply_is_what_is_left_of_a_screen_when_the_turn_is_over() {
        let shown = text(screen!("reply"));
        bare(&shown);
        assert!(shown.ends_with("  - Cherry\n\n  PONG"), "{shown}");
        assert!(shown.contains("❯ Reply with a short markdown bullet list"), "what was asked stays");
        assert_eq!(of(screen!("reply")).input, None);
    }

    #[test]
    fn the_spinner_and_its_tip_go_while_the_agent_works() {
        let shown = text(screen!("working"));
        bare(&shown);
        assert!(shown.ends_with("  /reWrite the numbers from 1 to 120, one per line."), "{shown}");
        let shown = text(screen!("working_long"));
        bare(&shown);
        assert!(shown.ends_with("  62\n  63"), "output that is streaming stays: {shown}");
    }

    #[test]
    fn fullscreen_notes_and_a_narrow_pane_and_a_named_session_are_known() {
        for (screen, last) in [
            (screen!("fullscreen"), "● PONG"),
            (screen!("fullscreen_long"), "  80"),
            (screen!("narrow"), "  PONG"),
            (screen!("narrow_renamed"), "     a-very-long-session-name-for-the-rule"),
        ] {
            let shown = text(screen);
            bare(&shown);
            assert!(shown.ends_with(last), "{last:?} should end:\n{shown}");
        }
        let shown = text(screen!("fullscreen_working"));
        bare(&shown);
        // Claude Code puts a space that does not break after the sign
        assert!(shown.ends_with("  ⎿ \u{a0}11 skills available"), "{shown}");
    }

    #[test]
    fn text_left_in_the_input_box_is_told_apart_and_the_hint_is_not_text() {
        let held = of(screen!("unsent"));
        bare(&held.lines.join("\n"));
        assert_eq!(held.input.as_deref(), Some("this text is typed but not sent"));
        assert_eq!(of(screen!("multiline")).input.as_deref(), Some("this text is typed but not sent\nsecond line of it"));
        assert_eq!(of(screen!("fresh")).input, None, "Try \"...\" is the program's own");
        assert!(text(screen!("fresh")).ends_with("~/work"), "{}", text(screen!("fresh")));
    }

    #[test]
    fn a_dialog_and_a_shell_are_returned_whole() {
        for screen in [screen!("permission"), screen!("exited")] {
            let whole: Vec<&str> = screen.lines().map(str::trim_end).filter(|l| !l.is_empty() && !is_summary(l)).collect();
            let kept = of(screen);
            assert_eq!(kept.lines.iter().filter(|l| !l.is_empty()).collect::<Vec<_>>(), whole.iter().collect::<Vec<_>>());
            assert_eq!(kept.input, None);
        }
    }

    #[test]
    fn a_title_is_the_session_name_without_the_spinner_and_never_the_programs_own() {
        for (title, name) in [
            ("osc-name-one", Some("osc-name-one")),
            ("osc name two ünï", Some("osc name two ünï")),
            ("✳ River geography", Some("River geography")),
            ("⠂ working on it", Some("working on it")),
            ("🚀 launch", Some("🚀 launch")),
            ("*starred*", Some("*starred*")),
            ("Claude Code", None),
            ("✳ Claude Code", None),
            ("  ", None),
            ("", None),
        ] {
            assert_eq!(session_title(title), name, "{title:?}");
        }
    }

    #[test]
    fn the_last_lines_do_not_start_with_empty_ones() {
        let lines: Vec<String> = ["a", "", "b", "", "c"].map(str::to_string).to_vec();
        assert_eq!(last(lines.clone(), 2), ["c"]);
        assert_eq!(last(lines.clone(), 3), ["b", "", "c"]);
        assert_eq!(last(lines.clone(), 9), lines);
        assert!(last(Vec::new(), 3).is_empty());
    }

    #[test]
    fn only_a_whole_box_at_the_left_edge_counts() {
        let rule = "─".repeat(20);
        // no line under it, the sign indented, a rule above other text
        for screen in [format!("a\n{rule}\n❯ x"), format!("a\n{rule}\n ❯ 1. Yes\n{rule}"), format!("a\n{rule}\nb\n{rule}")] {
            assert_eq!(text(&screen), screen);
        }
        // a reply that draws a rule of its own keeps it
        assert_eq!(text(&format!("● a\n{rule}\n  b\n\n{rule}\n❯ \n{rule}\n  status")), format!("● a\n{rule}\n  b"));
        assert_eq!(of(&format!("{rule}\n! ls\n{rule}")).input.as_deref(), Some("ls"));
        assert!(of("").lines.is_empty());
    }

    #[test]
    fn a_spinner_is_a_sign_with_a_running_word_or_a_time() {
        for yes in ["✻ Pondering…", "· Topsy-turvying… (3s · ↓ 12 tokens)", "* Doodling…", "✻ Baked for 3s · done 5:35 PM", "✶ Cooked for 2m 3s"] {
            assert!(is_spinner(yes), "{yes}");
        }
        for no in ["● PONG", "* a list item", "  ✻ indented…", "- waiting…", "· good for 3 people", "· wait for 5s then retry", "✻"] {
            assert!(!is_spinner(no), "{no}");
        }
        // the line a turn leaves goes wherever it is; a running word only goes above the box
        assert_eq!(text("● one\n\n✻ Baked for 1s · done 5:35 PM\n\n● two\n* more to come…\n● three"), "● one\n\n● two\n* more to come…\n● three");
    }
}
