//! `allow-passthrough`: it reads `on` unset, and nothing is sent on until it is set. Set to `on`,
//! the listed sequences a program wraps for the outer terminal reach it while the pane is on
//! screen, and nothing else does; `all` takes the panes off screen too.
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(20);

fn count(c: &Client, needle: &str) -> usize {
    c.text().matches(needle).count()
}

/// The line that makes `printf` print `body` as an OSC inside an envelope. The typed line holds
/// only backslashes, so it is never taken for the sequence.
fn wrapped(body: &str) -> String {
    format!("printf '\\033Ptmux;\\033\\033]{body}\\007\\033\\\\'")
}

/// Run `line`, then wait for the shell to get past it.
fn run(t: &mut Check, c: &mut Client, line: &str, mark: u32) {
    c.send_str(&format!("{line}; echo done-$(({mark}+0))-\r"));
    t.ok("the shell went on", c.wait_seen(&format!("done-{mark}-"), LONG));
}

#[test]
fn q_forward() {
    let mut e = Env::new("qfw");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_forward");
    let mut c = e.client(100, 30, &["new", "-s", "n"]);
    assert!(e.has_client(), "the client did not attach");
    assert!(c.wait_drawn(LONG), "the client drew nothing");

    t.section("not set");
    t.ok("the option reads on", e.out(&["show-options", "-gv", "allow-passthrough"]).trim() == "on");
    run(&mut t, &mut c, &wrapped("9;4;1;11"), 1);
    t.ok("nothing is sent on", count(&c, "\x1b]9;4;1;11\x07") == 0);

    t.section("set to on");
    e.out(&["set-option", "-g", "allow-passthrough", "on"]);
    run(&mut t, &mut c, &wrapped("9;4;1;22"), 2);
    t.ok("progress reaches the terminal", wait_until(LONG, || count(&c, "\x1b]9;4;1;22\x07") == 1));
    run(&mut t, &mut c, &wrapped("1337;SetBadgeFormat=aGk="), 3);
    t.ok("a badge too", wait_until(LONG, || count(&c, "\x1b]1337;SetBadgeFormat=aGk=\x07") == 1));
    run(&mut t, &mut c, &wrapped("1337;ReportCellSize"), 4);
    run(&mut t, &mut c, "printf '\\033]6;1;bg;red;brightness;33\\007'", 5);
    run(&mut t, &mut c, &wrapped("6;1;bg;red;brightness;44"), 6);
    t.ok("a tab color too", wait_until(LONG, || count(&c, "\x1b]6;1;bg;red;brightness;44\x07") == 1));
    t.ok("a query is not sent on", count(&c, "\x1b]1337;ReportCellSize") == 0);
    t.ok("an unwrapped one is not either", count(&c, "\x1b]6;1;bg;red;brightness;33") == 0);

    t.section("a pane that is not on screen");
    e.out(&["new-window", "-d", "-t", "n:"]);
    let hidden = format!("{}; {}; echo hidden-$((20+22))", wrapped("9;4;1;55"), wrapped("9;4;0"));
    e.out(&["send-keys", "-t", "n:1", &hidden, "Enter"]);
    t.ok("the hidden shell ran", wait_until(LONG, || e.out(&["capture-pane", "-p", "-t", "n:1"]).contains("hidden-42")));
    t.ok("what takes the bar away goes out", wait_until(LONG, || count(&c, "\x1b]9;4;0\x07") == 1));
    t.ok("what puts one up does not", count(&c, "\x1b]9;4;1;55") == 0);

    t.section("all, off, and unset");
    e.out(&["set-option", "-g", "allow-passthrough", "all"]);
    let hidden = format!("{}; echo all-$((20+22))", wrapped("9;4;1;66"));
    e.out(&["send-keys", "-t", "n:1", &hidden, "Enter"]);
    t.ok("with all, a hidden pane's goes out", wait_until(LONG, || count(&c, "\x1b]9;4;1;66\x07") == 1));
    e.out(&["set-option", "-g", "allow-passthrough", "off"]);
    run(&mut t, &mut c, &wrapped("9;4;1;77"), 7);
    e.out(&["set-option", "-gu", "allow-passthrough"]);
    run(&mut t, &mut c, &wrapped("9;4;1;88"), 8);
    t.ok("off sends nothing", count(&c, "\x1b]9;4;1;77") == 0);
    t.ok("neither does unset", count(&c, "\x1b]9;4;1;88") == 0);

    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(5));
    e.kill_server();
    t.finish();
}
