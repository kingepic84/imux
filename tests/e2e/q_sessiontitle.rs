//! The name of a Claude Code session comes from the terminal title its program sets: with the name
//! before it, also when the title comes before the first report, never from the shell's titles or
//! from another program's. (What becomes of the names after a restart, and when the session they
//! belong to is over, is in `q_sessionstale`.)
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(30);

#[test]
fn q_sessiontitle() {
    let mut e = Env::new("qst");
    let mut t = Check::new("q_sessiontitle");
    let d = p(&e.dir);
    // titles itself before it reports, as Claude Code does, then takes a title from each line typed
    let agent = e.write(
        "titled.sh",
        "#!/bin/sh\ntitle() { printf '\\033]0;%s\\007' \"$1\"; }\nreport() { printf '\\033]7501;state=idle:app=%s\\033\\\\' \"$1\"; }\ntitle \"${FIRST:-Claude Code}\"\nreport \"${APP:-claude-code}\"\nwhile IFS= read -r line; do title \"$line\"; printf 'titled %s\\n' \"$line\"; done\n",
    );
    std::fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let conf = e.write("imux.conf", "set -g status off\nset -g default-size 100x30\nset -g restore-commands \"claude titled.sh\"\n");
    e.set("IMUX_CONFIG", &p(&conf));
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{d}:$PATH\"\nexport PATH\n")).unwrap();
    e.set("HOME", &p(&home));
    e.set("PATH", &format!("{d}:{}", std::env::var("PATH").unwrap_or_default()));
    e.session("st", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    let record = |e: &Env| e.out(&["agent", "get", "0"]);
    let has = |e: &Env, line: &str| wait_until(LONG, || record(e).lines().any(|l| l == line));
    let type_line = |e: &Env, text: &str| {
        e.run(&["send-keys", "-t", "%0", "-l", text]);
        e.run(&["send-keys", "-t", "%0", "Enter"]);
        assert!(e.shows("%0", &format!("titled {text}")), "{text} was not titled");
    };

    t.section("a title before the first report");
    // the shell's own title, as many prompts set one, before the program starts
    e.run(&["send-keys", "-t", "%0", "-l", "printf '\\033]0;user@host: ~\\007'; FIRST=given-at-start titled.sh"]);
    e.run(&["send-keys", "-t", "%0", "Enter"]);
    t.ok("is the session name", has(&e, "agent_session: given-at-start"));
    t.ok("and there is none before it", !record(&e).contains("previous_agent_session"));

    t.section("a title later");
    type_line(&e, "renamed once");
    t.ok("is the new name", has(&e, "agent_session: renamed once"));
    t.ok("with the one before it", has(&e, "previous_agent_session: given-at-start"));
    type_line(&e, "\u{2733} renamed once");
    type_line(&e, "Claude Code");
    type_line(&e, "second rename");
    t.ok("a spinner sign is no change, and the name taken off in between comes back", has(&e, "agent_session: second rename") && has(&e, "previous_agent_session: renamed once"));
    t.ok("the agent list shows it", e.out(&["agent", "list"]).contains("\tsecond rename\t"));
    e.run(&["agent", "name", "0", "boss"]);
    type_line(&e, "third rename");
    t.ok("a name given with imux agent name shows instead, whatever the title becomes", has(&e, "agent_session: third rename") && e.out(&["agent", "list"]).contains("\tboss\t"));
    e.run(&["agent", "name", "0", "--clear"]);
    t.ok("and without it the session's name shows again", e.out(&["agent", "list"]).contains("\tthird rename\t"));
    type_line(&e, "second rename");

    t.section("a name that is said");
    // as the hook does when Claude Code will not put the name in the title
    assert!(has(&e, "agent_session: second rename"));
    e.run(&["agent", "session", "0", "said by the hook"]);
    type_line(&e, "a topic of its own");
    type_line(&e, "another topic");
    t.ok("titles do not change it", has(&e, "agent_session: said by the hook") && has(&e, "previous_agent_session: second rename"));
    e.run(&["agent", "session", "0", "--clear"]);
    type_line(&e, "titled again");
    t.ok("until it is taken off", has(&e, "agent_session: titled again"));
    type_line(&e, "third rename");
    type_line(&e, "second rename");

    t.section("not Claude Code");
    e.run(&["new-window", "-d", "-t", "st", "-n", "x"]);
    let other = e.out(&["list-panes", "-a", "-F", "#{window_name} #{pane_id}"]).lines().find_map(|l| l.strip_prefix("x %")).expect("the new window").to_string();
    assert!(e.ready(&format!("%{other}"), Duration::from_millis(500)));
    e.run(&["send-keys", "-t", &format!("%{other}"), "-l", "APP=some-agent FIRST=their-title titled.sh"]);
    e.run(&["send-keys", "-t", &format!("%{other}"), "Enter"]);
    t.ok("its titles name no session", wait_until(LONG, || e.out(&["agent", "get", &other]).contains("agent: some-agent")) && !e.out(&["agent", "get", &other]).contains("agent_session"));
    e.kill_server();
    t.finish();
}
