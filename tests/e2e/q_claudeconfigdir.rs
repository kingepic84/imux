//! `imux setup` and `imux skill path` follow CLAUDE_CONFIG_DIR, the directory Claude Code reads its
//! settings and skills from: the skill, the hook script and settings.json go there and not to
//! ~/.claude. `--claude-dir` still wins, and an empty value counts as not set.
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

    t.section("CLAUDE_CONFIG_DIR names the directory");
    let cfg = e.path("elsewhere/claude");
    e.set("CLAUDE_CONFIG_DIR", &p(&cfg));
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("setup succeeds", r.code == 0);
    t.matches("it says the script is installed there", "claude hook: installed .*elsewhere/claude/imux-claude-hook.sh", &r.all());
    t.ok("the script is in that directory", std::fs::read_to_string(cfg.join("imux-claude-hook.sh")).map(|s| s.starts_with("#!/bin/sh")).unwrap_or(false));
    let settings = std::fs::read_to_string(cfg.join("settings.json")).unwrap_or_default();
    t.matches("settings.json calls it by its whole path", "sh .*elsewhere/claude/imux-claude-hook.sh session", &settings);
    t.matches("for the way back too", "sh .*elsewhere/claude/imux-claude-hook.sh resume", &settings);
    t.ok("the skill is beside it", cfg.join("skills/imux/SKILL.md").exists());
    t.ok("nothing is written to ~/.claude", !home.join(".claude").exists());
    let r = e.run(&["skill", "path"]);
    t.ok("imux skill path says where it went", r.all().trim() == p(&cfg.join("skills/imux/SKILL.md")));
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.matches("a second run changes nothing", "claude hook: already installed", &r.all());

    t.section("a settings.json already in that directory is added to, not replaced");
    let mine = e.path("mine/claude");
    std::fs::create_dir_all(&mine).unwrap();
    let own = "{\"permissions\":{\"allow\":[\"Bash(ls)\"]}}\n";
    std::fs::write(mine.join("settings.json"), own).unwrap();
    e.set("CLAUDE_CONFIG_DIR", &p(&mine));
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    let now = std::fs::read_to_string(mine.join("settings.json")).unwrap_or_default();
    t.ok("the hook is added", r.code == 0 && now.contains("imux-claude-hook.sh session") && now.contains("imux-claude-hook.sh resume"));
    t.ok("and what was in it stays", now.contains("\"permissions\":{\"allow\":[\"Bash(ls)\"]}"));
    t.ok("the file as it was is kept", std::fs::read_to_string(mine.join("settings.json.imux-backup")).unwrap_or_default() == own);

    t.section("the flag wins, an empty value is not set");
    let flag = e.path("flagdir");
    let r = e.run(&["setup", "--no-man", "--no-shell", "--claude-dir", &p(&flag)]);
    t.ok("--claude-dir beats the variable for the hook", r.code == 0 && flag.join("imux-claude-hook.sh").exists());
    e.set("CLAUDE_CONFIG_DIR", "");
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("an empty variable falls back to ~/.claude", r.code == 0 && home.join(".claude/imux-claude-hook.sh").exists() && home.join(".claude/skills/imux/SKILL.md").exists());
    t.finish();
}
