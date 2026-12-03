//! tmux spellings and flags that real tools and people use: `new-session -A`, `attach-session`, `a`,
//! `at`, `new-session` without `-d`, the flags found missing by running tmux's own command list
//! against imux (`-d`, `-v` of display-message, `-p` of show-options, `-t` of the environment
//! commands, `-S` and `-k` of new-window, `-S` of refresh-client, `-t` of next-window), the
//! variables the tools read, and the local tally of what imux did not take (`imux doctor`).
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(20);

#[test]
fn q_tmuxspell() {
    let mut e = Env::new("qts");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_tmuxspell");

    t.section("tmux's names for new and attach");
    let mut c = e.client(100, 30, &["new-session", "-A", "-s", "spell"]);
    t.ok("new-session -A -s makes the session and attaches", e.has_client() && c.wait_drawn(LONG) && e.all(&["ls"]).contains("spell:"));
    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(5));
    let mut c = e.client(100, 30, &["new-session", "-As", "spell"]);
    t.ok("-As (the flags together) finds it again", e.has_client() && c.wait_drawn(LONG) && e.all(&["ls"]).lines().filter(|l| l.starts_with("spell:")).count() == 1);
    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(5));
    for name in ["attach-session", "a", "at"] {
        let mut c = e.client(100, 30, &[name, "-t", "spell"]);
        t.ok(&format!("{name} -t attaches"), e.has_client() && c.wait_drawn(LONG));
        c.send(b"\x02d");
        c.wait_exit(Duration::from_secs(5));
    }
    let mut c = e.client(100, 30, &["new-session", "-s", "plain"]);
    t.ok("new-session without -d attaches too", e.has_client() && c.wait_drawn(LONG) && e.all(&["ls"]).contains("plain:"));

    t.section("flags the socket took none of");
    let r = e.run(&["new-session", "-A", "-d", "-s", "spell", "-P", "-F", "#{session_name}"]);
    t.ok("new-session -A -d on a session that is there says so and makes no second", r.code == 0 && r.out.trim() == "spell" && e.all(&["ls"]).lines().filter(|l| l.starts_with("spell:")).count() == 1);
    let r = e.run(&["new-session", "-A", "-d", "-s", "fresh", "-E", "-e", "QTS_VAR=seen", "-P", "-F", "#{session_name}"]);
    t.ok("and on a name that is not there makes it (-E, -e taken)", r.code == 0 && r.out.trim() == "fresh" && e.all(&["ls"]).contains("fresh:"));
    let r = e.run(&["display-message", "-p", "-d", "100", "-v", "shown"]);
    t.ok("display-message takes -d and -v", r.code == 0 && r.out.trim() == "shown");
    t.ok("show-options takes -p", e.out(&["show-options", "-p", "-v", "status"]).trim() == "on");
    e.run(&["set-environment", "-t", "spell", "QTS_ENV", "kept"]);
    t.ok("set-environment and show-environment take -t", e.out(&["show-environment", "-t", "spell", "QTS_ENV"]).trim() == "QTS_ENV=kept");
    e.run(&["new-window", "-d", "-t", "spell:", "-n", "one"]);
    e.run(&["new-window", "-d", "-t", "spell:", "-n", "two"]);
    let r = e.run(&["new-window", "-d", "-S", "-n", "one", "-P", "-F", "#{window_name}"]);
    t.ok("new-window -S -n selects the window of that name", r.code == 0 && r.out.trim() == "one" && e.out(&["list-windows", "-t", "spell", "-F", "#{window_name}"]).lines().filter(|l| *l == "one").count() == 1);
    let r = e.run(&["new-window", "-d", "-k", "-t", "spell:1", "-n", "made", "-P", "-F", "#{window_index}:#{window_name}"]);
    t.ok("new-window -k replaces the window at that number", r.code == 0 && r.out.trim() == "1:made" && !e.out(&["list-windows", "-t", "spell", "-F", "#{window_name}"]).contains("one"));
    t.ok("-k does not close the only window of a session", e.run(&["new-window", "-d", "-k", "-t", "fresh:0"]).code != 0);
    t.ok("refresh-client -S is a redraw", e.run(&["refresh-client", "-S"]).code == 0 || e.all(&["refresh-client", "-S"]).contains("no client"));
    t.ok("next-window -t names a session", e.run(&["next-window", "-t", "plain"]).code == 0);
    t.ok("previous-window and last-window do", e.run(&["previous-window", "-t", "plain"]).code == 0 && e.run(&["last-window", "-t", "plain"]).code == 0);

    t.section("break-pane from the socket");
    e.run(&["split-window", "-d", "-t", "spell:0"]);
    let r = e.run(&["break-pane", "-d", "-n", "broken", "-s", "spell:0.1", "-P", "-F", "#{window_name}:#{window_panes}"]);
    t.ok("-s, -n, -d and -P -F are taken", r.code == 0 && r.out.trim() == "broken:1");
    t.ok("the window is there, and the source kept one pane", e.out(&["list-windows", "-t", "spell", "-F", "#{window_name}:#{window_panes}"]).lines().any(|l| l == "broken:1"));
    t.ok("a window of one pane cannot be broken out", e.run(&["break-pane", "-s", "fresh:0"]).code != 0);

    t.section("variables");
    t.ok("history_size and history_limit", e.out(&["display-message", "-p", "#{history_size}/#{history_limit}"]).trim().ends_with("/50000"));
    t.ok("session_grouped and its kin say the session is in no group", e.out(&["display-message", "-p", "[#{session_group}][#{session_grouped}][#{session_group_size}]"]).trim() == "[][0][0]");

    t.section("what imux did not take is counted, by name only");
    let state = e.path("state");
    let file = state.join("compat-gaps.tsv");
    e.run(&["new-window", "-z", "secret-argument-text"]);
    e.run(&["new-window", "-z", "secret-argument-text"]);
    e.run(&["set-option", "-g", "no-such-option-here", "x"]);
    t.ok("the tally file is written", wait_until(LONG, || std::fs::read_to_string(&file).is_ok_and(|s| s.contains("flag new-window -z\t2"))));
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    t.ok("it holds the flag, counted", text.contains("flag new-window -z\t2"));
    t.ok("and the option", text.contains("option no-such-option-here\t1"));
    t.ok("no argument is in it", !text.contains("secret-argument-text"));
    t.ok("an error that is no gap (a missing session) is not counted", {
        e.run(&["has-session", "-t", "nobody-here"]);
        !std::fs::read_to_string(&file).unwrap_or_default().contains("nobody-here")
    });
    let doctor = e.all(&["doctor"]);
    t.matches("imux doctor shows the top of it", r"tmux gaps: \d+ seen, most often: flag new-window -z x2", &doctor);

    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(5));
    e.kill_server();
    t.finish();
}
