//! Agents work without configuration: `agent-control` is on, and the kind `claude` is there without
//! being listed, also as what `agent start` starts when no kind is given and `worktree-command` is
//! empty. An entry in `agent-kind`, the option `worktree-command`, `restore-commands` and
//! `agent-control off` still say otherwise. And `last-pane` takes a window.
use crate::support::*;
use std::time::Duration;

#[test]
fn q_agentdefault() {
    let mut e = Env::new("qad");
    let mut t = Check::new("q_agentdefault");
    let d = p(&e.dir);
    // stand-ins that say their own name, report that they are idle, and read what is typed
    for name in ["claude", "other.sh"] {
        let script = e.write(name, "#!/bin/sh\necho \"started ${0##*/}\"\nprintf '\\033]7501;state=idle:app=claude-code\\033\\\\'\nwhile read -r line; do echo \"heard $line\"; done\n");
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let conf = e.write("imux.conf", "set -g status off\nset -g default-size 100x30\n");
    e.set("IMUX_CONFIG", &p(&conf));
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{d}:$PATH\"\nexport PATH\n")).unwrap();
    e.set("HOME", &p(&home));
    e.set("PATH", &format!("{d}:{}", std::env::var("PATH").unwrap_or_default()));
    e.session("ad", "w");
    let newpane = |e: &Env| {
        let pane = e.out(&["split-window", "-d", "-P", "-F", "#{pane_id}", "-t", "ad:", "-l", "3"]).trim().to_string();
        assert!(e.ready(&pane, Duration::from_millis(500)));
        pane
    };
    let start = |e: &Env, name: &str, kind: &[&str]| {
        let pane = newpane(e);
        let mut args = vec!["agent", "start", name, "--pane", &pane, "--json"];
        args.extend_from_slice(kind);
        (e.run(&args), pane)
    };

    t.section("out of the box");
    let (r, pane) = start(&e, "first", &[]);
    t.ok("agent start without a kind starts claude", r.code == 0 && e.shows(&pane, "started claude"));
    t.ok("and it can be prompted", e.run(&["agent", "prompt", "first", "hello there"]).code == 0 && e.shows(&pane, "heard hello there"));
    let (r, pane) = start(&e, "second", &["--kind", "claude"]);
    t.ok("so does the kind claude, which nothing lists", r.code == 0 && e.shows(&pane, "started claude"));

    t.section("what the user says");
    e.run(&["set", "-g", "agent-kind", "claude=other.sh"]);
    e.run(&["set", "-g", "restore-commands", "claude other.sh"]);
    let (r, pane) = start(&e, "third", &["--kind", "claude"]);
    t.ok("an entry for claude takes its place", r.code == 0 && e.shows(&pane, "started other.sh"));
    let (r, pane) = start(&e, "fourth", &[]);
    t.ok("also without a kind", r.code == 0 && e.shows(&pane, "started other.sh"));
    e.run(&["set", "-g", "agent-kind", ""]);
    e.run(&["set", "-g", "worktree-command", "other.sh"]);
    let (r, pane) = start(&e, "fifth", &[]);
    t.ok("worktree-command comes before the kind claude", r.code == 0 && e.shows(&pane, "started other.sh"));
    e.run(&["set", "-g", "worktree-command", ""]);
    e.run(&["set", "-g", "restore-commands", "other.sh"]);
    let (r, _) = start(&e, "sixth", &[]);
    t.ok("claude taken off restore-commands is not started", r.code == 1 && r.err.contains("\"code\":\"permission_denied\""));
    e.run(&["set", "-g", "agent-control", "off"]);
    let (r, _) = start(&e, "seventh", &[]);
    t.ok("with agent-control off nothing is started", r.code == 1 && r.err.contains("agent-control"));
    t.ok("or prompted", e.run(&["agent", "prompt", "first", "again"]).code != 0);

    t.section("last-pane -t");
    e.run(&["new-window", "-d", "-t", "ad", "-n", "two"]);
    e.run(&["split-window", "-t", "ad:two"]);
    let active = |e: &Env| e.var("ad:two", "#{pane_index}");
    t.ok("the new pane is active", active(&e) == "1");
    t.ok("goes back in the window it names", e.run(&["last-pane", "-t", "ad:two"]).code == 0 && active(&e) == "0");
    t.ok("and forth, by its short name", e.run(&["lastp", "-t", "ad:two"]).code == 0 && active(&e) == "1");
    e.run(&["new-window", "-d", "-t", "ad", "-n", "one"]);
    t.ok("a window with one pane has none", e.run(&["last-pane", "-t", "ad:one"]).code != 0);
    e.kill_server();
    t.finish();
}
