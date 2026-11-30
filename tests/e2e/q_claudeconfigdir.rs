//! `imux setup` and `imux skill path` follow CLAUDE_CONFIG_DIR, the directory Claude Code reads its
//! settings and skills from: the skill goes there, Claude Code registers the plugin there, and the
//! hooks of an earlier imux are taken out of the settings.json there and not of ~/.claude's.
//! `--claude-dir` still wins, and an empty value counts as not set.
use crate::support::*;

#[test]
fn q_claudeconfigdir() {
    let mut e = Env::new("qccd");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_claudeconfigdir");
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    e.set("HOME", &p(&home));
    for v in ["XDG_DATA_HOME", "ZDOTDIR", "XDG_CONFIG_HOME"] {
        e.unset(v);
    }
    let bin = e.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(format!("{}/tests/fixtures/fake_claude.sh", env!("CARGO_MANIFEST_DIR")), bin.join("claude")).unwrap();
    e.set("PATH", &format!("{}:/usr/bin:/bin", p(&bin)));
    let log = e.path("claude.log");
    e.set("FAKE_CLAUDE_LOG", &p(&log));
    let asked = || std::fs::read_to_string(&log).unwrap_or_default();
    let all_for = |dir: &str| asked().lines().count() == 2 && asked().lines().all(|l| l.starts_with(&format!("{dir}|plugin ")));
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();
    let old = "{\"permissions\":{\"allow\":[\"Bash(ls)\"]},\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"command\":\"sh ~/claude/imux-claude-hook.sh session\"}]}]}}\n";

    t.section("CLAUDE_CONFIG_DIR names the directory");
    let cfg = e.path("elsewhere/claude");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(cfg.join("settings.json"), old).unwrap();
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::write(home.join(".claude/settings.json"), old).unwrap();
    e.set("CLAUDE_CONFIG_DIR", &p(&cfg));
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("setup succeeds", r.code == 0);
    t.ok("Claude Code is asked with that directory", all_for(&p(&cfg)));
    t.ok("the skill is in that directory", cfg.join("skills/imux/SKILL.md").exists());
    t.ok("the old hooks are taken out there, and closing a pane is allowed", read(&cfg.join("settings.json")) == "{\"permissions\":{\"allow\":[\"Bash(ls)\", \"mcp__plugin_imux_imux__close\"]}}\n");
    t.ok("the file as it was is kept", read(&cfg.join("settings.json.imux-backup")) == old);
    t.ok("nothing in ~/.claude is touched", read(&home.join(".claude/settings.json")) == old && !home.join(".claude/skills").exists());
    let r = e.run(&["skill", "path"]);
    t.ok("imux skill path says where it went", r.all().trim() == p(&cfg.join("skills/imux/SKILL.md")));
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.matches("a second run changes nothing", "claude plugin: already installed", &r.all());

    t.section("the flag wins, an empty value is not set");
    let flag = e.path("flagdir");
    std::fs::create_dir_all(&flag).unwrap();
    std::fs::write(flag.join("settings.json"), old).unwrap();
    std::fs::remove_file(&log).unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell", "--claude-dir", &p(&flag)]);
    t.ok("--claude-dir beats the variable for the plugin", r.code == 0 && all_for(&p(&flag)) && !read(&flag.join("settings.json")).contains("imux-claude-hook"));
    e.set("CLAUDE_CONFIG_DIR", "");
    std::fs::remove_file(&log).unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("an empty variable falls back to ~/.claude, and Claude Code gets none", r.code == 0 && all_for("unset") && home.join(".claude/skills/imux/SKILL.md").exists());
    t.ok("and the old hooks there are taken out", !read(&home.join(".claude/settings.json")).contains("imux-claude-hook"));
    t.finish();
}
