//! A session name never outlives its session. After a restore it comes back only with its
//! conversation: not to a pane that starts a new session, and not to whatever runs there after a
//! resume that failed. It goes when the program shows its own name for a title, and with a new run
//! of the program in the same pane.
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(30);

/// Stands for Claude Code. `--resume ID` brings a conversation back (ID `gone` is not there any
/// more); without it the session is new, and `RESUME=ID` says it reports that id to come back to.
/// It titles itself with its own name when new, reports, and takes a title from each line.
const CLAUDE: &str = r#"#!/bin/sh
title() { printf '\033]0;%s\007' "$1"; }
if [ "${1:-}" = --resume ]; then
  id=$2
  [ "$id" != gone ] || { echo "No conversation found with session ID: $id"; exit 1; }
else
  id=${RESUME:-}
  [ -n "${NOTITLE:-}" ] || title "Claude Code"
fi
printf '\033]7501;state=idle:app=claude-code\033\\'
imux pane report-agent --source claude-hook --agent claude-code --state idle -- claude ${id:+--resume "$id"}
echo "claude is up ${id:-new}"
while IFS= read -r line; do
  # leaves a finished report behind, which stays after it
  [ "$line" != leave ] || { printf '\033]7501;state=done:app=claude-code\033\\'; read -r line; exit 0; }
  title "$line"
  echo "titled $line"
done
"#;

#[test]
fn q_sessionstale() {
    let mut e = Env::new("qss");
    let mut t = Check::new("q_sessionstale");
    let d = p(&e.dir);
    let claude = e.write("claude", CLAUDE);
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(BIN, e.path("imux")).unwrap();
    let conf = e.write("imux.conf", "set -g status off\nset -g default-size 100x30\n");
    e.set("IMUX_CONFIG", &p(&conf));
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{d}:$PATH\"\nexport PATH\n")).unwrap();
    e.set("HOME", &p(&home));
    e.set("PATH", &format!("{d}:{}", std::env::var("PATH").unwrap_or_default()));
    e.session("st", "resumed");
    for window in ["fresh", "gone"] {
        e.run(&["new-window", "-d", "-t", "st", "-n", window]);
    }
    let pane_of = |e: &Env, window: &str| {
        e.out(&["list-panes", "-a", "-F", "#{window_name} %#{pane_index} #{pane_id}"])
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{window} ")).and_then(|l| l.split(' ').nth(1)))
            .expect("the window is there")
            .to_string()
    };
    let record = |e: &Env, pane: &str| e.out(&["agent", "get", pane.trim_start_matches('%')]);
    let has = |e: &Env, pane: &str, line: &str| wait_until(LONG, || record(e, pane).lines().any(|l| l == line));
    let enter = |e: &Env, pane: &str, text: &str| {
        e.run(&["send-keys", "-t", pane, "-l", text]);
        e.run(&["send-keys", "-t", pane, "Enter"]);
    };
    let title = |e: &Env, pane: &str, text: &str| {
        enter(e, pane, text);
        assert!(e.shows(pane, &format!("titled {text}")), "{text} was not titled");
    };
    let start = |e: &Env, pane: &str, command: &str, up: &str| {
        enter(e, pane, command);
        assert!(e.shows(pane, &format!("claude is up {up}")), "{command} did not come up");
    };

    let (resumed, fresh, gone) = (pane_of(&e, "resumed"), pane_of(&e, "fresh"), pane_of(&e, "gone"));
    for pane in [&resumed, &fresh, &gone] {
        assert!(e.ready(pane, Duration::from_millis(500)));
    }
    start(&e, &resumed, "RESUME=kept claude", "kept");
    start(&e, &fresh, "claude", "new");
    start(&e, &gone, "RESUME=gone claude", "gone");
    for (pane, name) in [(&resumed, "kept"), (&fresh, "unprompted"), (&gone, "doomed")] {
        title(&e, pane, &format!("{name}-first"));
        title(&e, pane, &format!("{name}-second"));
        assert!(has(&e, pane, &format!("agent_session: {name}-second")), "{}", record(&e, pane));
    }

    t.section("a restore");
    t.ok("the names are saved", e.run(&["save", "named"]).code == 0);
    e.kill_server();
    e.session("other", "w");
    assert_eq!(e.run(&["restore", "named"]).code, 0);
    let (resumed, fresh, gone) = (pane_of(&e, "resumed"), pane_of(&e, "fresh"), pane_of(&e, "gone"));
    assert!(e.shows(&resumed, "claude is up kept"));
    t.ok(
        "a resumed conversation has its name and the one before it",
        has(&e, &resumed, "agent_session: kept-second") && has(&e, &resumed, "previous_agent_session: kept-first"),
    );
    assert!(e.shows(&fresh, "claude is up new"));
    assert!(has(&e, &fresh, "agent: claude-code"));
    t.ok("a pane that starts a new session has neither", !record(&e, &fresh).contains("agent_session"));
    t.ok("the agent list does not show the old name", !e.out(&["agent", "list"]).contains("unprompted"));
    assert!(e.shows(&gone, "No conversation found"));
    start(&e, &gone, "claude", "new");
    assert!(has(&e, &gone, "agent: claude-code"));
    t.ok("what runs after a failed resume does not get them", !record(&e, &gone).contains("agent_session"));
    t.ok("nor a session started with another id", {
        enter(&e, &gone, "leave");
        enter(&e, &gone, "bye");
        assert!(e.ready(&gone, Duration::from_millis(500)));
        start(&e, &gone, "RESUME=elsewhere claude", "elsewhere");
        !record(&e, &gone).contains("agent_session")
    });
    t.ok("and they are not saved again", {
        e.run(&["save", "again"]);
        !std::fs::read_to_string(e.path("state/snapshots/again.imux")).unwrap_or_default().contains("doomed")
    });

    t.section("the program's own name for a title");
    title(&e, &resumed, "Claude Code");
    t.ok("says the session has no name", wait_until(LONG, || !record(&e, &resumed).lines().any(|l| l.starts_with("agent_session:"))));
    t.ok("and the one it had is the one before", has(&e, &resumed, "previous_agent_session: kept-second"));
    title(&e, &resumed, "kept-second");
    t.ok("a name that comes back is not also the one before", has(&e, &resumed, "agent_session: kept-second") && !record(&e, &resumed).contains("previous_agent_session"));
    e.run(&["agent", "session", resumed.trim_start_matches('%'), "said by the hook"]);
    title(&e, &resumed, "\u{2733} Claude Code");
    title(&e, &resumed, "more");
    t.ok("but a said name stays", record(&e, &resumed).lines().any(|l| l == "agent_session: said by the hook"));

    t.section("a new run in the same pane");
    // it ends without clearing its record, which stays to be seen when it says it is done
    enter(&e, &resumed, "leave");
    assert!(has(&e, &resumed, "state: done"));
    enter(&e, &resumed, "bye");
    assert!(e.ready(&resumed, Duration::from_millis(500)));
    assert!(record(&e, &resumed).contains("agent_session: said by the hook"), "the record is still there: {}", record(&e, &resumed));
    e.run(&["agent", "name", resumed.trim_start_matches('%'), "boss"]);
    start(&e, &resumed, "NOTITLE=1 claude", "new");
    t.ok("starts without the names of the one before", wait_until(LONG, || !record(&e, &resumed).contains("agent_session")));
    t.ok("the name given with imux agent name stays", record(&e, &resumed).lines().any(|l| l == "name: boss"));
    e.kill_server();
    t.finish();
}
