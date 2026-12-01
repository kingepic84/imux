//! `examples/claude-hook.sh`, the script of imux's Claude Code plugin: `resume` (at the start of a
//! session) and `prompt` (with every prompt) tell imux how to bring the conversation back. A new or
//! cleared session has no conversation on disk yet, so a restored pane starts a new session
//! (`claude`) instead of failing to resume it; from the first prompt on it is `claude --resume
//! SESSION_ID`. The id comes from `session_id` or else from the name of the transcript, and the
//! script prints nothing and succeeds outside imux and on odd input. The session's name is not its
//! business.
use crate::support::*;
use std::process::Command;
use std::time::Duration;

#[test]
fn q_claudehook() {
    let mut e = Env::new("qch");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_claudehook");
    let script = format!("{}/examples/claude-hook.sh", env!("CARGO_MANIFEST_DIR"));
    // the script calls `imux`: a directory with that name first on PATH
    let bin = e.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(BIN, bin.join("imux")).unwrap();
    e.set("PATH", &format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()));
    let transcript = e.write("sessions/0b1f6c3e-aaaa-bbbb-cccc-123456789abc.jsonl", "{\"type\":\"user\"}\n{\"type\":\"custom-title\",\"customTitle\":\"Homelab and imux\",\"sessionId\":\"x\"}\n");
    let tr = p(&transcript);

    t.section("outside imux and on odd input it does nothing and succeeds");
    for what in ["resume", "prompt", "session", "nonsense", ""] {
        let out = Command::new("sh")
            .arg(&script)
            .arg(what)
            .env_remove("IMUX_ENV")
            .env_remove("IMUX_PANE_ID")
            .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()))
            .output()
            .expect("sh runs");
        t.ok(&format!("'{what}' outside imux: status 0 and no output"), out.status.success() && out.stdout.is_empty() && out.stderr.is_empty());
    }

    t.section("in a pane that reports as an agent");
    // panes run login shells, which start from the profile: PATH has to be set there
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{}:$PATH\"\nexport PATH\n", bin.display())).unwrap();
    e.set("HOME", &p(&home));
    e.session("ch", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    hold(&e, "0");
    let report = "printf '\\033]7501;state=idle:app=claude-code\\033\\\\' >/dev/tty; n=0; until imux agent get \"$IMUX_PANE_ID\" >/dev/null 2>&1 || [ $n -ge 300 ]; do n=$((n+1)); done";
    // run the hook on `json`, and give back what imux saved to bring the pane back
    let saved = |what: &str, json: &str, name: &str| {
        let (rc, o) = in_pane(&e, "0", &format!("{report}; printf '%s' '{json}' | sh {script} {what}; echo hook-rc=$?"));
        assert!(rc == 0 && o.trim() == "hook-rc=0", "{what}: {o}");
        assert_eq!(e.run(&["save", name]).code, 0);
        std::fs::read_to_string(e.path(&format!("state/snapshots/{name}.imux"))).unwrap_or_default()
    };
    let missing = format!("{{\"session_id\":\"sess-new\",\"transcript_path\":\"{}\",\"source\":\"startup\"}}", p(&e.path("sessions/not-there.jsonl")));
    let snap = saved("resume", &missing, "fresh");
    t.ok("a session that has had no prompt is started anew", snap.contains("+resume 1 claude") && !snap.contains("sess-new"));
    let snap = saved("prompt", &missing, "prompted");
    t.ok("with its first prompt it is resumed by its id", snap.contains("+resume 3 claude --resume sess-new"));
    let json = format!("{{\"session_id\":\"sess-111\",\"transcript_path\":\"{tr}\",\"source\":\"resume\"}}");
    let snap = saved("resume", &json, "resumed");
    t.ok("a conversation that is on disk is resumed, with the id from session_id", snap.contains("+resume 3 claude --resume sess-111"));
    let (_, o) = in_pane(&e, "0", "imux agent get \"$IMUX_PANE_ID\"");
    t.ok("the hook gives no session name", !o.contains("agent_session"));

    t.section("the id from the name of the transcript");
    let only_path = format!("{{\"transcript_path\":\"{tr}\"}}");
    let snap = saved("resume", &only_path, "bypath");
    t.ok("and takes the id from the transcript's name", snap.contains("--resume 0b1f6c3e-aaaa-bbbb-cccc-123456789abc"));
    let working = "printf '\\033]7501;state=working:app=claude-code\\033\\\\' >/dev/tty; n=0; until imux agent get \"$IMUX_PANE_ID\" | grep -q 'state: working' || [ $n -ge 300 ]; do n=$((n+1)); done";
    let (_, o) = in_pane(&e, "0", &format!("{working}; printf '%s' '{only_path}' | sh {script} prompt; imux agent get \"$IMUX_PANE_ID\""));
    t.ok("the hook keeps the state the pane is in", o.contains("state: working"));

    t.section("the session's name, only when Claude Code will not title the terminal");
    let titled = |env: &str, json: &str| in_pane(&e, "0", &format!("{report}; printf '%s' '{json}' | {env} sh {script} prompt; imux agent get \"$IMUX_PANE_ID\"")).1;
    let named = |title: &str| format!("{{\"session_id\":\"s\",\"transcript_path\":\"{tr}\",\"session_title\":\"{title}\"}}");
    for env in ["", "CLAUDE_CODE_DISABLE_TERMINAL_TITLE=0", "CLAUDE_CODE_DISABLE_TERMINAL_TITLE="] {
        let o = titled(env, &named("from the input"));
        t.ok(&format!("'{env}': the title takes care of it, the hook says nothing"), !o.contains("agent_session"));
    }
    let o = titled("CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1", &named("from the input"));
    t.ok("with titles off the hook gives the name from session_title", o.contains("agent_session: from the input"));
    let o = titled("CLAUDE_CODE_DISABLE_TERMINAL_TITLE=TRUE", &only_path);
    t.ok("or else from the transcript", o.contains("agent_session: Homelab and imux") && o.contains("previous_agent_session: from the input"));
    let config = e.path("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("settings.json"), "{\n  \"terminalTitleFromRename\" : false\n}\n").unwrap();
    let o = titled(&format!("CLAUDE_CONFIG_DIR={}", p(&config)), &named("by the setting"));
    t.ok("also when the setting keeps /rename out of the title", o.contains("agent_session: by the setting"));
    let project = e.path("project");
    std::fs::create_dir_all(project.join(".claude")).unwrap();
    std::fs::write(project.join(".claude/settings.local.json"), "{\"terminalTitleFromRename\":false}").unwrap();
    let o = titled("", &format!("{{\"session_id\":\"s\",\"cwd\":\"{}\",\"session_title\":\"of the project\"}}", p(&project)));
    t.ok("in the project's settings too", o.contains("agent_session: of the project"));
    let unnamed = e.write("sessions/unnamed.jsonl", "{\"type\":\"user\"}\n");
    let json = format!("{{\"session_id\":\"s\",\"transcript_path\":\"{}\"}}", p(&unnamed));
    let o = titled("CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1", &json);
    t.ok("a prompt that comes without a name takes none off", o.contains("agent_session: of the project"));
    let (_, o) = in_pane(&e, "0", &format!("printf '%s' '{json}' | sh {script} resume; imux agent get \"$IMUX_PANE_ID\""));
    t.ok("nor does resuming one, while the titles tell", o.contains("agent_session: of the project"));
    let (_, o) = in_pane(&e, "0", &format!("printf '%s' '{json}' | CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1 sh {script} resume; imux agent get \"$IMUX_PANE_ID\""));
    t.ok("with titles off, resuming a conversation without a name takes the other's off", !o.lines().any(|l| l.starts_with("agent_session:")) && o.contains("previous_agent_session: of the project"));
    let (_, o) = in_pane(&e, "0", &format!("imux agent name \"$IMUX_PANE_ID\" boss; printf '%s' '{}' | CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1 sh {script} prompt; imux agent list", named("renamed again")));
    t.ok("a name given with imux agent name shows instead", o.contains("\tboss\t") && !o.contains("\trenamed again\t"));
    e.kill_server();
    t.finish();
}
