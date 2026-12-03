//! `imux setup --restart`, which the install script and a Homebrew imux run after an install or an
//! upgrade: a server in which only shells are at their prompts is restarted at once, without
//! attaching, and its sessions come back with the next client; one with a running program is left
//! alone (there is no terminal to ask on here) and the program is named.
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(20);

#[test]
fn q_upgrade() {
    let mut e = Env::new("qup");
    e.set("IMUX_CONFIG", "/dev/null");
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    e.set("HOME", &p(&home));
    let mut t = Check::new("q_upgrade");
    let setup = ["setup", "--no-man", "--no-skill", "--no-shell", "--restart"];

    t.section("a program is running");
    // `exec`: whatever the shell does with a last command, the pane's program is then `sleep`
    assert_eq!(e.run(&["new-session", "-d", "-s", "up", "exec sleep 300"]).code, 0);
    assert!(wait_until(LONG, || e.out(&["list-panes", "-a", "-F", "#{pane_current_command}"]).contains("sleep")), "sleep did not start");
    let server = e.out(&["display-message", "-p", "#{pid}"]);
    let r = e.run(&setup);
    t.ok("it is named and the server is not restarted", r.code == 0 && r.out.contains("These are running and would end: sleep (pane %0)") && r.out.contains("was not restarted"));
    t.ok("the same server still runs", e.out(&["display-message", "-p", "#{pid}"]) == server);
    e.kill_server();

    t.section("only a shell");
    assert_eq!(e.run(&["new-session", "-d", "-s", "up"]).code, 0);
    assert!(e.ready("up:", Duration::from_millis(600)));
    let r = e.run(&setup);
    t.ok("it restarts without a question", r.code == 0 && r.out.contains("the server has ended and its sessions are saved") && !r.out.contains("[y/N]"));
    t.ok("and does not attach: no server is left until the next client", e.run(&["ls"]).code != 0);

    t.section("no server");
    let r = e.run(&setup);
    t.ok("there is nothing to do", r.code == 0 && !r.out.contains("restart"));
    e.kill_server();
    t.finish();
}
