//! The plugin's hooks name the script through the plugin's own directory, never as `~/...`, which
//! Claude Code does not run properly. The entries that imux 0.2.0 to 0.3.2 wrote into settings.json,
//! with `~` or with the whole path, are taken out (and nothing else changed); a second run changes
//! nothing.
use crate::support::*;

#[test]
fn q_hookpath() {
    let mut e = Env::new("qhp");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_hookpath");
    let home = e.path("home");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    e.set("HOME", &p(&home));
    for v in ["XDG_DATA_HOME", "ZDOTDIR", "XDG_CONFIG_HOME"] {
        e.unset(v);
    }
    let bin = e.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(format!("{}/tests/fixtures/fake_claude.sh", env!("CARGO_MANIFEST_DIR")), bin.join("claude")).unwrap();
    e.set("PATH", &format!("{}:/usr/bin:/bin", p(&bin)));
    let script = p(&home.join(".claude/imux-claude-hook.sh"));
    let settings = home.join(".claude/settings.json");
    let hooks = home.join(".local/share/imux/claude-plugin/plugin/hooks/hooks.json");

    t.section("the plugin's hooks");
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    let text = std::fs::read_to_string(&hooks).unwrap_or_default();
    t.ok("setup succeeds", r.code == 0);
    t.ok("the commands name the script through the plugin's directory", ["session", "resume"].iter().all(|w| text.contains(&format!("sh \\\"${{CLAUDE_PLUGIN_ROOT}}/hooks/imux-claude-hook.sh\\\" {w}"))));
    t.ok("and none holds a tilde", !text.contains('~'));

    for (what, name) in [("with a tilde", "~/.claude/imux-claude-hook.sh"), ("with the whole path", script.as_str())] {
        t.section(&format!("a settings.json that an earlier imux wrote {what}"));
        let old = format!("{{\n  \"permissions\": {{ \"allow\": [\"Bash(ls)\"] }},\n  \"hooks\": {{\n    \"SessionStart\": [\n      {{ \"hooks\": [\n        {{ \"type\": \"command\", \"command\": \"sh {name} session\" }},\n        {{ \"type\": \"command\", \"command\": \"sh {name} resume\" }}\n      ] }}\n    ],\n    \"UserPromptSubmit\": [\n      {{ \"hooks\": [{{ \"type\": \"command\", \"command\": \"sh {name} session\" }}] }}\n    ]\n  }}\n}}\n");
        std::fs::write(&settings, &old).unwrap();
        let _ = std::fs::remove_file(home.join(".claude/settings.json.imux-backup"));
        let r = e.run(&["setup", "--no-man", "--no-shell"]);
        let now = std::fs::read_to_string(&settings).unwrap_or_default();
        t.ok("setup succeeds", r.code == 0);
        t.matches("it says it took the old entries out", "took 3 hooks of imux's own out of", &r.all());
        t.ok("only what else was in the file is left, and the rule for closing panes", now == "{\n  \"permissions\": { \"allow\": [\"Bash(ls)\", \"mcp__plugin_imux_imux__close\"] }\n}\n");
        t.ok("the file as it was is kept", std::fs::read_to_string(home.join(".claude/settings.json.imux-backup")).unwrap_or_default() == old);
        let r = e.run(&["setup", "--no-man", "--no-shell"]);
        t.ok("a second run changes nothing", !r.all().contains("claude hooks:") && std::fs::read_to_string(&settings).unwrap_or_default() == now);
    }
    t.finish();
}
