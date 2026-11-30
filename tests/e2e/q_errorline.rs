//! A command that fails at a terminal says so once, as one plain line: no JSON log line beside it.
//! The log line goes to `IMUX_LOG_FILE` when that is set; what reads the streams of a command
//! (a script) still gets it on the standard error, as before.
use crate::support::*;
use std::time::Duration;

#[test]
fn q_errorline() {
    let mut e = Env::new("qerr");
    e.set("IMUX_CONFIG", "/dev/null");
    e.unset("IMUX_LOG");
    e.unset("IMUX_LOG_FILE");
    let mut t = Check::new("q_errorline");
    e.session("er", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    // a pane is a terminal; the words after the command tell when it has ended
    let typed = |command: &str, mark: &str| {
        e.run(&["send-keys", "-t", "%0", "-l", &format!("clear; {command}; echo {mark}-$((1+1))")]);
        e.run(&["send-keys", "-t", "%0", "Enter"]);
        assert!(e.shows("%0", &format!("^{mark}-2")), "{command} did not end: {}", e.capture("%0"));
        e.run(&["capture-pane", "-p", "-J", "-t", "%0"]).out
    };

    t.section("at a terminal");
    let seen = typed(&format!("{BIN} kill-pane -t %99"), "ONE");
    t.ok("the plain line is there", seen.lines().any(|l| l.starts_with("imux: can't find pane")));
    t.ok("and no JSON beside it", !seen.contains("\"level\""));
    let seen = typed(&format!("{BIN} agent prompt --timeout 5 0 x"), "TWO");
    t.ok("the same for words the command line does not take", seen.lines().any(|l| l.starts_with("imux: ")) && !seen.contains("\"level\""));

    t.section("the log file");
    let log = e.path("client.log");
    let seen = typed(&format!("IMUX_LOG_FILE={} {BIN} kill-pane -t %99", p(&log)), "THREE");
    t.ok("the terminal shows the plain line alone", seen.contains("imux: can't find pane") && !seen.contains("\"level\""));
    let text = e.read("client.log");
    t.ok("and the file gets the log line", text.contains("\"level\":\"error\"") && text.contains("can't find pane"));

    t.section("a script");
    let r = e.run(&["kill-pane", "-t", "%99"]);
    t.ok("the plain line is on the standard output and the log line on the standard error", r.code == 1 && r.out.starts_with("imux: can't find pane") && r.err.contains("\"level\":\"error\""));
    e.kill_server();
    t.finish();
}
