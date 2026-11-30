//! `imux setup` names the hook script in settings.json by its whole path and never as `~/...`, which
//! Claude Code does not run properly. A settings.json that imux 0.2.0 to 0.3.1 wrote with `~` gets
//! those entries written again with the whole path (and nothing else changed); a second run changes
//! nothing.
use crate::support::*;

#[test]
fn q_hookpath() {
    let mut e = Env::new("qhp");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_hookpath");
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    e.set("HOME", &p(&home));
    for v in ["XDG_DATA_HOME", "ZDOTDIR", "XDG_CONFIG_HOME"] {
        e.unset(v);
    }
    let script = p(&home.join(".claude/imux-claude-hook.sh"));
    let settings = home.join(".claude/settings.json");

    t.section("a new settings.json");
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    let text = std::fs::read_to_string(&settings).unwrap_or_default();
    t.ok("setup succeeds", r.code == 0);
    t.ok("the commands name the script by its whole path", text.contains(&format!("sh {script} session")) && text.contains(&format!("sh {script} resume")));
    t.ok("and no command starts with a tilde", !text.contains("sh ~"));

    t.section("a settings.json that an earlier imux wrote with a tilde");
    let old = "{\n  \"permissions\": { \"allow\": [\"Bash(ls)\"] },\n  \"hooks\": {\n    \"SessionStart\": [\n      { \"hooks\": [\n        { \"type\": \"command\", \"command\": \"sh ~/.claude/imux-claude-hook.sh session\" },\n        { \"type\": \"command\", \"command\": \"sh ~/.claude/imux-claude-hook.sh resume\" }\n      ] }\n    ],\n    \"UserPromptSubmit\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"sh ~/.claude/imux-claude-hook.sh session\" }] }\n    ]\n  }\n}\n";
    std::fs::write(&settings, old).unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    let now = std::fs::read_to_string(&settings).unwrap_or_default();
    t.ok("setup succeeds", r.code == 0);
    t.matches("it says it took the old entries out", "took out 3 hooks of imux's own from before", &r.all());
    t.ok("the entries name the script by its whole path now", now.contains(&format!("sh {script} session")) && now.contains(&format!("sh {script} resume")));
    t.ok("none is left with a tilde", !now.contains("sh ~"));
    t.ok("what else was in the file stays", now.contains("\"permissions\": { \"allow\": [\"Bash(ls)\"] }"));
    t.ok("the file as it was is kept", std::fs::read_to_string(home.join(".claude/settings.json.imux-backup")).unwrap_or_default() == old);
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.matches("a second run changes nothing", "already calls the script", &r.all());
    t.ok("the file is the same", std::fs::read_to_string(&settings).unwrap_or_default() == now);
    t.finish();
}
