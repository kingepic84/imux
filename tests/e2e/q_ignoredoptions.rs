//! An option imux accepts and ignores can be read back: `show-window-options -v allow-rename`, which
//! a file manager runs at its start, answers what tmux shows (off) instead of failing, and a value
//! that was set is the one shown.
use crate::support::*;

#[test]
fn q_ignoredoptions() {
    let e = Env::new("qio");
    let mut t = Check::new("q_ignoredoptions");
    e.session("io", "w");
    t.section("not set");
    let r = e.run(&["show-window-options", "-v", "allow-rename"]);
    t.ok("allow-rename reads as off", r.code == 0 && r.out.trim() == "off");
    let r = e.run(&["show-options", "-gv", "allow-passthrough"]);
    // on, not the other multiplexer's off: imux always unwraps a passthrough envelope
    t.ok("allow-passthrough reads as on, by the other command", r.code == 0 && r.out.trim() == "on");
    let r = e.run(&["show-options", "-g", "allow-set-title"]);
    t.ok("without -v it shows the name too", r.code == 0 && r.out.trim() == "allow-set-title on");
    t.ok("a name that is not an option is still an error", e.run(&["show-options", "-gv", "no-such-option"]).code != 0);
    t.section("set");
    e.run(&["set", "-g", "allow-rename", "on"]);
    t.ok("what was set is shown", e.out(&["show-window-options", "-v", "allow-rename"]).trim() == "on");
    e.run(&["set", "-gu", "allow-rename"]);
    t.ok("unset goes back", e.out(&["show-window-options", "-v", "allow-rename"]).trim() == "off");
    t.section("from a pane, with command-from-panes as it is by default");
    // a file manager reads these at its start and stops if the read fails; writing stays refused
    let cmd = format!("$BIN show-window-options -v allow-rename > {r}/read 2>&1; $BIN set-window-option automatic-rename off > {r}/write 2>&1; $BIN help > {r}/unknown 2>&1; echo done > {r}/done", r = e.dir.display());
    e.run(&["new-window", "-d", "-t", "io", &cmd]);
    t.ok("the pane finished", wait_until(std::time::Duration::from_secs(10), || e.read("done").trim() == "done"));
    t.ok("it can read an option", e.read("read").trim() == "off");
    t.ok("a word that is no command gets the usage, not a refusal", e.read("unknown").starts_with("usage: imux") && !e.read("unknown").contains("not allowed"));
    t.ok("it cannot set one", e.read("write").contains("not allowed from a pane"));
    e.kill_server();
    t.finish();
}
