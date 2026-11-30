//! What is shown of a Claude Code pane is what it said: the agent panel's preview and the `read`
//! and `prompt_agent` tools leave out its input box, the status lines under it and the spinner
//! above it, so even one or two lines are lines of the reply. `agent read` and `capture-pane` show
//! the screen as it is.
use crate::support::*;
use std::io::Write;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(40);

#[test]
fn q_agentpreview() {
    let mut e = Env::new("qapv");
    let mut t = Check::new("q_agentpreview");
    let d = p(&e.dir);
    // draws what Claude Code draws: a reply, the line a turn leaves, the input box, and what is
    // under it; each line typed into it is answered the same way
    let agent = e.write(
        "claude_like.sh",
        "#!/bin/sh\nrule='────────────────────────────────────────'\nreport() { \"$BIN\" pane report-agent --source like --agent claude-code --state \"$1\" >/dev/null 2>&1; }\ndraw() {\n  printf '\\033[2J\\033[H'\n  printf '● REPLY-ONE to %s\\n  REPLY-TWO\\n\\n✻ Baked for 1s · done 5:35 PM\\n\\n%s\\n❯ \\n%s\\n  STATUSLINE ctx 5%%\\n  FOOTER auto mode on\\n' \"$1\" \"$rule\" \"$rule\"\n}\ndraw start\nreport idle\nwhile IFS= read -r line; do\n  report working\n  draw \"$line\"\n  report done\ndone\n",
    );
    std::fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let conf = e.write("imux.conf", "set -g status off\nset -g default-size 100x30\nset -g agent-control on\nset -g agent-panel full\nset -g agent-panel-preview-lines 3\n");
    e.set("IMUX_CONFIG", &p(&conf));
    for v in ["IMUX_ENV", "IMUX_PANE_ID", "IMUX_SOCKET_PATH"] {
        e.unset(v);
    }
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{d}:$PATH\"\nexport PATH\n")).unwrap();
    e.set("HOME", &p(&home));
    e.set("PATH", &format!("{d}:{}", std::env::var("PATH").unwrap_or_default()));
    e.session("ap", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    hold(&e, "0");

    let pipe = p(&e.path("mcp.in"));
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let mut pane = String::new();
    std::thread::scope(|scope| {
        let e = &e;
        let served = scope.spawn(|| in_pane(e, "0", &format!("{BIN} mcp <{pipe} >{d}/mcp.out")));
        let mut input = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
        let mut id = 0;
        let mut call = |tool: &str, arguments: &str| {
            id += 1;
            writeln!(input, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"{tool}\",\"arguments\":{arguments}}}}}").unwrap();
            let start = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},");
            let mut line = String::new();
            assert!(
                wait_until(LONG, || {
                    line = e.read("mcp.out").lines().find(|l| l.starts_with(&start) && l.ends_with('}')).unwrap_or("").to_string();
                    !line.is_empty()
                }),
                "no answer to {tool} {arguments}"
            );
            let root = imux::jsonedit::parse(&line).expect("JSON");
            let text = root.member("result").and_then(|r| r.member("content")).and_then(|c| c.items()).and_then(|c| c[0].member("text")).and_then(|x| x.str()).unwrap_or("").to_string();
            (text, line.contains("\"isError\":true"))
        };

        let (text, _) = call("open", "{}");
        pane = text.strip_prefix("opened ").unwrap_or("").to_string();
        assert!(e.ready(&pane, Duration::from_millis(500)));
        let (_, failed) = call("run", &format!("{{\"pane\":\"{pane}\",\"command\":\"claude_like.sh\",\"wait_for\":\"FOOTER\"}}"));
        t.ok("the agent draws its screen", !failed);
        assert!(wait_until(LONG, || e.all(&["agent", "get", pane.trim_start_matches('%')]).contains("state: idle")), "the agent never reported");

        t.section("the tools");
        let (text, failed) = call("read", &format!("{{\"pane\":\"{pane}\",\"lines\":2}}"));
        t.ok("two lines are two lines of the reply", !failed && text == "● REPLY-ONE to start\n  REPLY-TWO");
        let (text, _) = call("read", &format!("{{\"pane\":\"{pane}\",\"lines\":1}}"));
        t.ok("one line is the reply's last", text == "  REPLY-TWO");
        let (text, failed) = call("prompt_agent", &format!("{{\"pane\":\"{pane}\",\"text\":\"again\",\"lines\":2}}"));
        t.ok("a prompt returns the reply and nothing under it", !failed && text == "state: done\n--- the pane shows:\n● REPLY-ONE to again\n  REPLY-TWO");
        drop(input);
        let (code, _) = served.join().unwrap();
        t.ok("the server ends when its input does", code == 0);
    });

    t.section("the command line shows the screen as it is");
    let r = e.run(&["agent", "read", pane.trim_start_matches('%'), "--lines", "30"]);
    t.ok("agent read keeps the status lines", r.out.contains("STATUSLINE") && r.out.contains("FOOTER"));

    t.section("the preview of the agent panel");
    let mut c = e.client(100, 30, &["attach", "-t", "ap"]);
    assert!(e.has_client(), "the client did not attach");
    assert!(c.wait_screen("STATUSLINE", LONG), "the pane itself shows its status line before the panel opens:\n{}", c.screen_text());
    c.send(b"\x02A");
    // the full panel covers the pane, so what is left on the screen is the panel's own
    let covered = wait_until(LONG, || {
        let seen = c.screen_text();
        seen.contains("REPLY-TWO") && seen.contains("REPLY-ONE to again") && !seen.contains("STATUSLINE")
    });
    let seen = c.screen_text();
    t.ok(&format!("it shows the reply:\n{seen}"), covered);
    t.ok("and not what is under it", !seen.contains("FOOTER") && !seen.contains("Baked for") && !seen.contains('❯'));
    c.send(b"q");
    e.kill_server();
    t.finish();
}
