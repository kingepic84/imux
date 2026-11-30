//! The files of the Claude Code plugin `imux setup` writes: a marketplace with the one plugin,
//! which starts `imux mcp`, under `$XDG_DATA_HOME/imux` or `~/.local/share/imux`. They are brought
//! up to date and otherwise left alone; a skill put elsewhere or kept as a symlink changes nothing
//! about them. No permission rule is written.
use crate::support::*;

#[test]
fn q_setupplugin() {
    let mut e = Env::new("qsp");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_setupplugin");
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    e.set("HOME", &p(&home));
    for v in ["XDG_DATA_HOME", "ZDOTDIR", "XDG_CONFIG_HOME"] {
        e.unset(v);
    }
    e.set("PATH", "/usr/bin:/bin");
    let source = home.join(".local/share/imux/claude-plugin");
    let market = source.join(".claude-plugin/marketplace.json");
    let manifest = source.join("plugin/.claude-plugin/plugin.json");
    let server = source.join("plugin/.mcp.json");
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();

    t.section("a fresh home");
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.ok("setup succeeds", r.code == 0);
    t.ok("the marketplace is named imux and holds the plugin", read(&market).contains("\"name\": \"imux\"") && read(&market).contains("\"source\": \"./plugin\""));
    t.ok("the manifest names this version", read(&manifest).contains(&format!("\"version\": \"{}\"", env!("CARGO_PKG_VERSION"))));
    t.ok("the server is imux mcp, found on PATH", read(&server).contains("\"command\": \"imux\", \"args\": [\"mcp\"]"));
    t.ok("the skill stays a skill of its own", home.join(".claude/skills/imux/SKILL.md").exists() && !home.join(".claude/skills/imux/.claude-plugin").exists());
    t.ok("nothing else is written in Claude Code's directory", std::fs::read_dir(home.join(".claude")).unwrap().count() == 1);

    t.section("an older copy is brought up to date");
    std::fs::write(&manifest, "{\"name\":\"imux\",\"version\":\"0.0.1\"}").unwrap();
    let r = e.run(&["setup", "--no-man", "--no-shell"]);
    t.matches("it says it updated", "claude plugin: updated", &r.all());
    t.ok("the manifest is current", read(&manifest).contains(env!("CARGO_PKG_VERSION")));

    t.section("where it goes");
    let data = e.path("data");
    e.set("XDG_DATA_HOME", &p(&data));
    let r = e.run(&["setup", "--no-man", "--no-shell", "--skill-path", &p(&e.path("mine/SKILL.md"))]);
    t.ok("XDG_DATA_HOME moves the plugin, and a skill put elsewhere does not stop it", r.code == 0 && data.join("imux/claude-plugin/plugin/.mcp.json").exists() && e.path("mine/SKILL.md").exists());
    t.matches("and the commands name that place", "claude plugin marketplace add .*data/imux/claude-plugin", &r.all());
    t.finish();
}
