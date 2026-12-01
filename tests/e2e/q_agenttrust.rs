//! `imux agent trust PANE` answers Claude Code's question whether to trust a folder, and only that
//! question: the option `agent-auto-trust` (off unless the user turns it on) and `agent-control`
//! have to allow it, and the agent itself has to report the question (blocked, kind permission, the
//! message "trust this folder"). The keys are the move down to "Yes" and Enter.
use crate::support::*;
use std::time::Duration;

fn fake(e: &Env, name: &str, message: &str) -> String {
    // reports the question, says what bytes it was given, then reports idle
    let script = format!(
        "#!/bin/sh\nprintf '\\033]7501;state=blocked:app=claude-code:kind=permission:msg=%s\\033\\\\' \"$(printf '{message}' | base64)\"\nstty raw -echo\nkeys=$(dd bs=4 count=1 2>/dev/null | od -An -tx1 | tr -d ' \\n')\necho \"keys=$keys\"\nprintf '\\033]7501;state=idle:app=claude-code\\033\\\\'\nsleep 60\n"
    );
    let path = e.write(name, &script);
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    p(&path)
}

#[test]
fn q_agenttrust() {
    let mut e = Env::new("qat");
    let mut t = Check::new("q_agenttrust");
    let trust = fake(&e, "trusting.sh", "trust this folder");
    let other = fake(&e, "other.sh", "approve Bash");
    let conf = e.write("imux.conf", "set -g status off\nset -g default-size 100x30\n");
    e.set("IMUX_CONFIG", &p(&conf));
    e.session("at", "w");
    let pane = |e: &Env, script: &str| {
        let id = e.out(&["split-window", "-d", "-P", "-F", "#{pane_id}", "-t", "at:", "-l", "3", &format!("{script}; true")]).trim().to_string();
        let number = id.trim_start_matches('%').to_string();
        let asking = wait_until(Duration::from_secs(10), || e.run(&["agent", "get", &number]).out.lines().any(|l| l == "state: blocked"));
        assert!(asking, "{script} never asked");
        number
    };

    t.section("off unless the user says so");
    t.ok("agent-auto-trust is off by default", e.out(&["show-options", "-gv", "agent-auto-trust"]).trim() == "off");
    let a = pane(&e, &trust);
    let r = e.run(&["agent", "trust", "--json", &a]);
    t.ok("trust is refused and names the option", r.code == 1 && r.err.contains("\"code\":\"permission_denied\"") && r.err.contains("agent-auto-trust"));

    t.section("on");
    e.run(&["set", "-g", "agent-auto-trust", "on"]);
    e.run(&["set", "-g", "agent-control", "off"]);
    let r = e.run(&["agent", "trust", "--json", &a]);
    t.ok("agent-control off still stops it", r.code == 1 && r.err.contains("agent-control"));
    e.run(&["set", "-g", "agent-control", "on"]);
    let r = e.run(&["agent", "trust", "--json", &a]);
    t.ok("it answers sent", r.code == 0 && r.out.contains(&format!("\"pane\":\"%{a}\",\"sent\":true")));
    t.ok("the agent got the Down key and Enter, and nothing before them", e.shows(&format!("%{a}"), "keys=1b5b420d"));
    t.ok("and went on", e.run(&["agent", "wait", "--until", "idle", "--timeout", "10", &a]).code == 0);
    let r = e.run(&["agent", "trust", "--json", &a]);
    t.ok("asked again, it is not asking", r.code == 1 && r.err.contains("\"code\":\"not_ready\""));

    t.section("only that question");
    let b = pane(&e, &other);
    let r = e.run(&["agent", "trust", "--json", &b]);
    t.ok("another blocked question is not answered", r.code == 1 && r.err.contains("\"code\":\"not_ready\""));
    // what reaches it from here on is the first it gets: nothing was typed by the refused call
    e.run(&["send-keys", "-t", &format!("%{b}"), "-l", "ABCD"]);
    t.ok("nothing was typed into it", e.shows(&format!("%{b}"), "keys=41424344"));
    let r = e.run(&["agent", "trust", "--json", "0"]);
    t.ok("a pane with no agent says so", r.code == 1 && r.err.contains("\"code\":\"agent_not_running\""));
    t.ok("and a pane that is not there", e.run(&["agent", "trust", "--json", "99"]).code == 1);
    e.kill_server();
    t.finish();
}
