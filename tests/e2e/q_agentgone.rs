//! A record does not outlive its program in a way that matters: once the shell is back and nothing
//! is left of the program that reported, an `idle` record goes, and `agent prompt` types nothing
//! into a pane whose reporter is over, also when a `done` record stays there. What the shell itself
//! or a command typed at it reports is tied to no program and stays.
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(30);

/// Reports a state as an agent does (`socket`: with `pane report-agent`), says it is up, and ends
/// with the first line it reads.
const AGENT: &str = r#"#!/bin/sh
if [ "${2:-}" = socket ]; then
  imux pane report-agent --source test --agent their-agent --state "$1" >/dev/null
else
  printf '\033]7501;state=%s:app=their-agent\033\\' "$1"
fi
echo "agent is up $1"
read -r line
echo "agent leaves"
"#;

#[test]
fn q_agentgone() {
    let mut e = Env::new("qag");
    let mut t = Check::new("q_agentgone");
    let d = p(&e.dir);
    let agent = e.write("agent.sh", AGENT);
    std::fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(BIN, e.path("imux")).unwrap();
    let conf = e.write("imux.conf", "set -g status off\nset -g default-size 100x30\nset -g agent-control on\n");
    e.set("IMUX_CONFIG", &p(&conf));
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{d}:$PATH\"\nexport PATH\n")).unwrap();
    e.set("HOME", &p(&home));
    e.set("PATH", &format!("{d}:{}", std::env::var("PATH").unwrap_or_default()));
    e.session("ag", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    let record = |e: &Env| e.run(&["agent", "get", "0"]);
    let state = |e: &Env, word: &str| wait_until(LONG, || record(e).out.lines().any(|l| l == format!("state: {word}")));
    let gone = |e: &Env| wait_until(LONG, || record(e).code != 0);
    let enter = |e: &Env, text: &str| {
        e.run(&["send-keys", "-t", "%0", "-l", text]);
        e.run(&["send-keys", "-t", "%0", "Enter"]);
    };
    let start = |e: &Env, how: &str| {
        e.run(&["clear-history", "-t", "%0"]);
        enter(e, "clear");
        assert!(wait_until(LONG, || !e.capture("%0").contains("agent is up")));
        enter(e, &format!("agent.sh {how}"));
        let said = format!("agent is up {}", how.split(' ').next().unwrap_or(""));
        assert!(e.shows("%0", &said), "{how} did not come up");
    };
    // a prompt that the shell would run if it got it
    let prompt = |e: &Env| e.run(&["agent", "prompt", "--json", "0", "echo ran-$((6*7))"]);

    for how in ["idle", "idle socket"] {
        t.section(&format!("an idle agent ({how})"));
        start(&e, how);
        t.ok("has a record while it runs", state(&e, "idle"));
        // several rounds of the server's housekeeping pass while it runs
        t.ok("which stays", !wait_until(Duration::from_secs(3), || record(&e).code != 0));
        enter(&e, "bye");
        assert!(e.shows("%0", "agent leaves"));
        t.ok("and goes when it has ended", gone(&e));
        let r = prompt(&e);
        t.ok("it cannot be prompted", r.code != 0 && format!("{}{}", r.out, r.err).contains("agent_not_running"));
        t.ok("and nothing ran in the shell", !e.capture("%0").contains("ran-42"));
    }

    t.section("a prompt reaches an agent that runs");
    start(&e, "idle");
    assert!(state(&e, "idle"));
    t.ok("it is typed", prompt(&e).code == 0 && e.shows("%0", "agent leaves"));
    assert!(gone(&e));

    t.section("a finished record stays to be seen");
    start(&e, "done");
    assert!(state(&e, "done"));
    enter(&e, "bye");
    assert!(e.shows("%0", "agent leaves"));
    t.ok("it is still there", !wait_until(Duration::from_secs(3), || record(&e).code != 0));
    let r = prompt(&e);
    t.ok("but it cannot be prompted", r.code != 0 && format!("{}{}", r.out, r.err).contains("the program that reported there has ended"));
    t.ok("and nothing ran in the shell", !e.capture("%0").contains("ran-42"));

    t.section("a report typed at the prompt");
    enter(&e, "imux pane report-agent --source me --agent by-hand --state idle");
    t.ok("is applied", wait_until(LONG, || record(&e).out.contains("agent: by-hand")));
    t.ok("and stays", !wait_until(Duration::from_secs(3), || record(&e).code != 0));
    e.kill_server();
    t.finish();
}
