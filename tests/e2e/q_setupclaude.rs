//! `imux setup` installs its Claude Code plugin, which holds the hook, and has Claude Code register
//! it; once that is done it takes the hooks an earlier imux put in settings.json out (keeping the
//! rest, with a copy of the old file) and removes the old script. Claude Code is left alone with
//! `--no-skill`, hooks are left alone with `--no-claude-hooks`, `--claude-dir` names another
//! directory, and without a working `claude` the commands to run are said and nothing is taken out.
use crate::support::*;

#[test]
fn q_setupclaude() {
    let mut e = Env::new("qsc");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_setupclaude");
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
    let source = home.join(".local/share/imux/claude-plugin");
    let hook = source.join("plugin/hooks/imux-claude-hook.sh");
    let claude = home.join(".claude");
    let settings = claude.join("settings.json");
    let script = claude.join("imux-claude-hook.sh");
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();

    t.section("a fresh home");
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("setup succeeds", r.code == 0);
    t.matches("it says the plugin is installed", "claude plugin: installed .*imux/claude-plugin\n", &r.all());
    t.matches("and registered", "claude plugin: imux@imux is installed and on", &r.all());
    t.ok("the script is in the plugin and is the shipped one", read(&hook).starts_with("#!/bin/sh") && read(&hook).contains("claude --resume"));
    t.ok("Claude Code was told of the marketplace and asked to install", asked() == format!("unset|plugin marketplace add {}\nunset|plugin install imux@imux\n", p(&source)));
    t.ok("no settings.json and no script are put in Claude Code's directory", !settings.exists() && !script.exists());
    t.ok("the skill is installed there", claude.join("skills/imux/SKILL.md").exists());
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.matches("a second run changes nothing", "claude plugin: already installed", &r.all());

    t.section("the hooks of an earlier imux");
    let old = format!("{{\"permissions\":{{\"allow\":[\"Bash(ls)\"]}},\"hooks\":{{\"UserPromptSubmit\":[{{\"hooks\":[{{\"type\":\"command\",\"command\":\"sh {} session\"}}]}}]}}}}\n", p(&script));
    let shipped = read(&hook);
    std::fs::write(&settings, &old).unwrap();
    std::fs::write(&script, &shipped).unwrap();
    let r = e.run_env(&["setup", "--no-man", "--no-shell"], &[("FAKE_CLAUDE_EXIT", "1")]);
    t.matches("when Claude Code refuses, setup says why and what to run", "not registered with Claude Code \\(fake claude: refused\\)(.*\\n)*.*claude plugin install imux@imux", &r.all());
    t.ok("and the old hooks keep working", r.code == 0 && read(&settings) == old && script.exists());
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.matches("once registered they are taken out", "claude hooks: took 1 hook of imux's own out of .*settings.json", &r.all());
    t.ok("what else was in the file stays", read(&settings) == "{\"permissions\":{\"allow\":[\"Bash(ls)\"]}}\n");
    t.ok("the file as it was is kept", read(&claude.join("settings.json.imux-backup")) == old);
    t.ok("the old script is removed", !script.exists());
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("a second run takes nothing out", !r.all().contains("claude hooks:"));
    std::fs::write(&settings, "{ // not strict JSON\n \"x\": \"imux agent name\"}").unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("a file that cannot be read safely is left as it is", read(&settings) == "{ // not strict JSON\n \"x\": \"imux agent name\"}");
    t.matches("and it says so", "could not be changed safely.*take imux's out of it yourself", &r.all());

    t.section("the ways to leave it alone");
    let other = e.path("other");
    std::fs::create_dir_all(&other).unwrap();
    e.set("HOME", &p(&other));
    std::fs::remove_file(&log).unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell", "--no-skill"]);
    t.ok("--no-skill leaves Claude Code alone", r.code == 0 && !other.join(".claude").exists() && !other.join(".local").exists() && asked().is_empty() && !r.all().contains("claude"));
    std::fs::create_dir_all(other.join(".claude")).unwrap();
    std::fs::write(other.join(".claude/settings.json"), &old).unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell", "--no-claude-hooks"]);
    let plugin = other.join(".local/share/imux/claude-plugin/plugin");
    t.ok("--no-claude-hooks installs a plugin without hooks", r.code == 0 && plugin.join(".mcp.json").exists() && !plugin.join("hooks").exists() && other.join(".claude/skills/imux/SKILL.md").exists());
    t.ok("and leaves the hooks that are there", read(&other.join(".claude/settings.json")) == old);
    let elsewhere = e.path("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("settings.json"), "{\"hooks\":{\"SessionStart\":[{\"hooks\":[{\"command\":\"sh ~/.claude/imux-claude-hook.sh resume\"}]}]}}").unwrap();
    std::fs::remove_file(&log).unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell", "--claude-dir", &p(&elsewhere)]);
    t.ok("--claude-dir tells Claude Code that directory", r.code == 0 && asked().lines().count() == 2 && asked().lines().all(|l| l.starts_with(&format!("{}|plugin ", p(&elsewhere)))));
    t.ok("and takes the old hooks out there", read(&elsewhere.join("settings.json")) == "{}");

    t.section("without Claude Code");
    e.set("PATH", "/usr/bin:/bin");
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("setup still succeeds", r.code == 0);
    t.matches("and says what to run", "claude was not found\\); to register it, run:\\n +claude plugin marketplace add .*\\n +claude plugin install imux@imux", &r.all());
    t.finish();
}
