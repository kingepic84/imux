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
    t.ok("so does allow-passthrough, by the other command", r.code == 0 && r.out.trim() == "off");
    let r = e.run(&["show-options", "-g", "allow-set-title"]);
    t.ok("without -v it shows the name too", r.code == 0 && r.out.trim() == "allow-set-title on");
    t.ok("a name that is not an option is still an error", e.run(&["show-options", "-gv", "no-such-option"]).code != 0);
    t.section("set");
    e.run(&["set", "-g", "allow-rename", "on"]);
    t.ok("what was set is shown", e.out(&["show-window-options", "-v", "allow-rename"]).trim() == "on");
    e.run(&["set", "-gu", "allow-rename"]);
    t.ok("unset goes back", e.out(&["show-window-options", "-v", "allow-rename"]).trim() == "off");
    e.kill_server();
    t.finish();
}
