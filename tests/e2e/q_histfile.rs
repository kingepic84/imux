//! A shell in a pane started by a test never writes the history of the user running the tests: a
//! bash killed while it saved left `~/.bash_history-PID.tmp` files behind, and the lines of every
//! test pane went into the real history.
use crate::support::*;
use std::time::Duration;

#[test]
fn q_histfile() {
    let e = Env::new("qhf");
    let mut t = Check::new("q_histfile");
    t.section("the shell of a pane");
    let out = e.path("histfile");
    let cmd = format!("printenv HISTFILE > {}; sleep 30", out.display());
    t.ok("a session starts", e.run(&["new-session", "-d", "-s", "h", &cmd]).code == 0);
    t.ok("sees HISTFILE=/dev/null", wait_until(Duration::from_secs(10), || e.read("histfile").trim() == "/dev/null"));
    e.run(&["kill-server"]);
}
