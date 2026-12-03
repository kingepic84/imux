//! A desktop notification a program in a pane asks for (`OSC 9`, `OSC 777 ; notify`), plain or in
//! a passthrough envelope, reaches the attached terminal in a sequence imux writes itself, with the
//! text cleaned. Progress reports that share `OSC 9` are not notifications, no more than a few go
//! out in a short time, and `allow-notifications off` stops them.
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(20);

fn count(c: &Client, needle: &str) -> usize {
    c.text().matches(needle).count()
}

#[test]
fn q_notify() {
    let mut e = Env::new("qnt");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_notify");
    let mut c = e.client(100, 30, &["new", "-s", "n"]);
    assert!(e.has_client(), "the client did not attach");
    assert!(c.wait_drawn(LONG), "the client drew nothing");
    // what a program prints is given to `printf`, which reads the escapes: the typed line itself
    // holds only backslashes, so it is never taken for the sequence
    let print = |c: &mut Client, what: &str| c.send_str(&format!("printf '{what}'\r"));

    t.section("both forms, plain and wrapped");
    print(&mut c, "\\033]9;build done\\007");
    t.ok("OSC 9 reaches the terminal", wait_until(LONG, || count(&c, "\x1b]9;build done\x07") == 1));
    print(&mut c, "\\033]777;notify;ci;all green\\007");
    t.ok("OSC 777 too, with its title", wait_until(LONG, || count(&c, "\x1b]777;notify;ci;all green\x07") == 1));
    print(&mut c, "\\033Ptmux;\\033\\033]9;from an envelope\\007\\033\\\\");
    t.ok("and one inside a passthrough envelope", wait_until(LONG, || count(&c, "\x1b]9;from an envelope\x07") == 1));

    t.section("what is not a notification");
    print(&mut c, "\\033]9;4;1;50\\007");
    // the marker after it says the line before has been through
    print(&mut c, "\\033]9;after progress\\007");
    t.ok("a later one arrives", wait_until(LONG, || count(&c, "\x1b]9;after progress\x07") == 1));
    t.ok("the progress report before it was not passed on", count(&c, "\x1b]9;4;1;50") == 0);

    t.section("the limit");
    for i in 0..8 {
        print(&mut c, &format!("\\033]9;burst {i}\\007"));
    }
    print(&mut c, "echo burst-$((20+22))-over");
    c.send_str("echo burst-$((20+22))-over\r");
    t.ok("the shell got through the burst", c.wait_seen("burst-42-over", LONG));
    t.ok("only the first of them went out, five in all with the one before", count(&c, "\x1b]9;burst 0\x07") == 1 && count(&c, "\x1b]9;burst 7\x07") == 0);

    t.section("off");
    t.ok("the option is on by default", e.out(&["show-options", "-gv", "allow-notifications"]).trim() == "on");
    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(5));
    e.kill_server();
    let conf = e.write("off.conf", "set -g allow-notifications off\n");
    e.set("IMUX_CONFIG", &p(&conf));
    let mut c = e.client(100, 30, &["new", "-s", "n"]);
    assert!(e.has_client(), "the client did not attach");
    assert!(c.wait_drawn(LONG), "the client drew nothing");
    print(&mut c, "\\033]9;unwanted\\007");
    c.send_str("echo after-$((20+22))\r");
    t.ok("the shell went on", c.wait_seen("after-42", LONG));
    t.ok("nothing was passed on", count(&c, "\x1b]9;unwanted") == 0);
    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(5));
    e.kill_server();
    t.finish();
}
