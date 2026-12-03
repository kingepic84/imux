//! With `tmux-compat` on, a pane says it is in a tmux altogether: `TERM_PROGRAM=tmux` and its
//! version beside `$TMUX`. Beside `$TMUX`, the outer terminal's `TERM_PROGRAM=iTerm.app` read as
//! that terminal's tmux integration, and Claude Code turned its full-screen renderer off. A value
//! the user gave is left alone, and with `tmux-compat off` the outer terminal's stays.
use crate::support::*;
use std::time::Duration;

#[test]
fn q_tmuxident() {
    let mut e = Env::new("qti");
    e.set("IMUX_CONFIG", "/dev/null");
    e.set("TERM_PROGRAM", "iTerm.app");
    e.set("LC_TERMINAL", "iTerm2");
    let mut t = Check::new("q_tmuxident");
    e.session("ti", "w");
    let seen = |e: &Env, file: &str, more: &[&str]| {
        let out = e.path(file);
        let cmd = format!("echo \"$TERM_PROGRAM|$TERM_PROGRAM_VERSION|$LC_TERMINAL|${{TMUX:+set}}\" > {}", out.display());
        let mut args = vec!["new-window", "-d", "-t", "ti"];
        args.extend_from_slice(more);
        args.push(&cmd);
        assert_eq!(e.run(&args).code, 0, "{args:?}");
        assert!(wait_until(Duration::from_secs(10), || !e.read(file).trim().is_empty()), "{file} was not written");
        e.read(file).trim().to_string()
    };

    t.section("tmux-compat on");
    t.ok("the pane says tmux, keeps the outer terminal's LC_TERMINAL, and has $TMUX", seen(&e, "on", &[]) == "tmux|3.4|iTerm2|set");
    t.ok("-e on the pane wins", seen(&e, "flag", &["-e", "TERM_PROGRAM=mine"]) == "mine|3.4|iTerm2|set");
    e.run(&["set-environment", "-g", "TERM_PROGRAM", "chosen"]);
    t.ok("so does set-environment", seen(&e, "env", &[]) == "chosen|3.4|iTerm2|set");
    e.run(&["set-environment", "-gr", "TERM_PROGRAM"]);

    t.section("tmux-compat off");
    e.run(&["set", "-g", "tmux-compat", "off"]);
    let off = seen(&e, "off", &[]);
    t.ok("the outer terminal's name stays and there is no $TMUX", off.starts_with("iTerm.app|") && off.ends_with("|iTerm2|"));
    e.kill_server();
    t.finish();
}
