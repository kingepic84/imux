//! `examples/claude-hook.sh session` takes the name of the Claude Code session from `session_title` in
//! the hook's input (Claude Code sends it with every prompt), and from the transcript only when the
//! input has none (an older Claude Code, or a title that is empty). The input is the fresher of the
//! two, since the transcript can lag, and text in the prompt that looks like the field is not taken
//! for it.
use crate::support::*;
use std::time::Duration;

#[test]
fn q_claudetitle() {
    let mut e = Env::new("qct");
    e.set("IMUX_CONFIG", "/dev/null");
    let mut t = Check::new("q_claudetitle");
    let script = format!("{}/examples/claude-hook.sh", env!("CARGO_MANIFEST_DIR"));
    // the script calls `imux`: a directory with that name first on PATH, also in the login shell of a pane
    let bin = e.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(BIN, bin.join("imux")).unwrap();
    e.set("PATH", &format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()));
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{}:$PATH\"\nexport PATH\n", bin.display())).unwrap();
    e.set("HOME", &p(&home));
    let transcript = e.write("sessions/title.jsonl", "{\"type\":\"custom-title\",\"customTitle\":\"Stale name\",\"sessionId\":\"x\"}\n");
    let tr = p(&transcript);
    e.session("ct", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    hold(&e, "0");
    let report = "printf '\\033]7501;state=idle:app=claude-code\\033\\\\' >/dev/tty; n=0; until imux agent get \"$IMUX_PANE_ID\" >/dev/null 2>&1 || [ $n -ge 300 ]; do n=$((n+1)); done";
    let hook = |json: &str| format!("printf '%s' '{json}' | sh {script} session; echo rc=$?; imux agent get \"$IMUX_PANE_ID\"");

    t.section("the name is in the input");
    let (rc, o) = in_pane(&e, "0", &format!("{report}; {}", hook(r#"{"session_id":"s1","hook_event_name":"UserPromptSubmit","prompt":"hello","session_title":"From the input"}"#)));
    t.ok("the hook succeeds", rc == 0 && o.contains("rc=0"));
    t.ok("the agent has that name, with no transcript at all", o.contains("agent_session: From the input"));

    t.section("the input is fresher than the transcript");
    let (_, o) = in_pane(&e, "0", &hook(&format!(r#"{{"session_title":"Fresh name","transcript_path":"{tr}"}}"#)));
    t.ok("the input's name wins over the transcript's", o.contains("agent_session: Fresh name") && !o.contains("agent_session: Stale name"));
    t.ok("and the name before it is kept", o.contains("previous_agent_session: From the input"));

    t.section("text in the prompt is not the field");
    let (_, o) = in_pane(&e, "0", &hook(r#"{"prompt":"say \"session_title\": \"fake\" please","session_title":"Real name"}"#));
    t.ok("the real field is taken, the prompt's quoted text is not", o.contains("agent_session: Real name") && !o.contains("fake"));
    let (_, o) = in_pane(&e, "0", &hook(r#"{"session_title":"Real again","prompt":"say \"session_title\": \"fake\" please"}"#));
    t.ok("also when the field comes first", o.contains("agent_session: Real again") && !o.contains("fake"));

    t.section("without a name in the input the transcript is read");
    let (_, o) = in_pane(&e, "0", &hook(&format!(r#"{{"transcript_path":"{tr}"}}"#)));
    t.ok("no field: the transcript's name", o.contains("agent_session: Stale name"));
    let (_, o) = in_pane(&e, "0", &hook(&format!(r#"{{"session_title":"","transcript_path":"{tr}"}}"#)));
    t.ok("an empty field: the transcript's name again, nothing changes", o.contains("agent_session: Stale name"));
    let (rc, o) = in_pane(&e, "0", &hook(r#"{"prompt":"hello"}"#));
    t.ok("neither: succeeds and changes nothing", rc == 0 && o.contains("rc=0") && o.contains("agent_session: Stale name"));
    e.kill_server();
    t.finish();
}
