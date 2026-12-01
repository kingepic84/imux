//! A restore that is asked for replaces a session of the same name that has been used. `imux
//! restore` does it at once; the key (`prefix C-r`) asks "Overwrite session 'x'? (y/n)" first, and
//! `n` leaves the session as it is. A session nobody has used is replaced without a question (see
//! q_restoreempty).
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(20);

#[test]
fn q_restoreover() {
    let mut e = Env::new("qro");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_restoreover");
    let windows = |e: &Env| e.all(&["list-windows", "-t", "zero"]).lines().count();

    t.section("a saved session of two windows, then one that has been used");
    let mut c = e.client(100, 30, &["new", "-s", "zero"]);
    assert!(e.has_client(), "the client did not attach");
    assert!(c.wait_drawn(LONG), "the client drew nothing");
    c.send(b"\x02c");
    t.ok("a second window is made", wait_until(LONG, || windows(&e) == 2));
    t.matches("it is saved", "saved 1 session as resurrect", &e.all(&["save", "resurrect"]));
    e.run(&["kill-window", "-t", "zero:1"]);
    t.ok("the session has one window again", wait_until(LONG, || windows(&e) == 1));
    c.send_str("echo used-$((20+22))\r");
    t.ok("and something is run in it", c.wait_seen("used-42", LONG));

    t.section("the key asks, and no leaves it alone");
    c.send(b"\x02\x12");
    t.ok("the question names the session", c.wait_seen("Overwrite session 'zero'", LONG));
    c.send(b"n");
    t.ok("the question goes", c.wait_gone("Overwrite session", LONG));
    t.ok("the session is as it was", windows(&e) == 1 && c.seen("used-42"));

    t.section("yes replaces it, and the client follows");
    c.send(b"\x02\x12");
    t.ok("asked again", c.wait_seen("Overwrite session 'zero'", LONG));
    c.send(b"y");
    t.ok("the saved session is back with its two windows", wait_until(LONG, || windows(&e) == 2));
    t.ok("there is one session of that name", e.all(&["ls"]).lines().filter(|l| l.starts_with("zero:")).count() == 1);
    t.ok("the client is still there", e.has_client());

    t.section("imux restore does not ask");
    e.run(&["kill-window", "-t", "zero:1"]);
    t.ok("one window again", wait_until(LONG, || windows(&e) == 1));
    c.send_str("echo used-again-$((20+22))\r");
    t.ok("used again", c.wait_seen("used-again-42", LONG));
    let r = e.all(&["restore", "resurrect"]);
    t.matches("it replaces and says so", "restored 1 session \\(1 replaced a used session\\)", &r);
    t.ok("the two windows are back", wait_until(LONG, || windows(&e) == 2));
    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(3));
    e.kill_server();
    t.finish();
}
