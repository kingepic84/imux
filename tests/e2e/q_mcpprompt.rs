//! The `prompt_agent` tool against a real server: without a wait it only sends, and a prompt that
//! ends the agent during a wait (as `/exit` ends Claude Code) is a success, not an error.
use crate::support::*;
use std::io::Write;
use std::time::Duration;

#[test]
fn q_mcpprompt() {
    let mut e = Env::new("qmcpp");
    let mut t = Check::new("q_mcpprompt");
    let d = p(&e.dir);
    let agent = e.write(
        "quit_agent.sh",
        "#!/bin/sh\nreport() { \"$BIN\" pane report-agent --source quit --agent quit --state \"$1\" >/dev/null 2>&1; }\nreport idle\nwhile IFS= read -r line; do\n  report working\n  if [ \"$line\" = /exit ]; then\n    echo goodbye\n    \"$BIN\" pane release-agent --source quit >/dev/null 2>&1\n    exit 0\n  fi\n  printf 'reply to %s\\n' \"$line\"\n  report done\ndone\n",
    );
    std::fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let conf = e.write(
        "imux.conf",
        "set -g status off\nset -g default-size 200x50\nset -g agent-control on\nset -g restore-commands \"claude quit_agent.sh\"\nset -g agent-kind \"quit=quit_agent.sh\"\n",
    );
    e.set("IMUX_CONFIG", &p(&conf));
    for v in ["IMUX_ENV", "IMUX_PANE_ID", "IMUX_SOCKET_PATH"] {
        e.unset(v);
    }
    let home = e.path("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join(".profile"), format!("PATH=\"{d}:$PATH\"\nexport PATH\n")).unwrap();
    e.set("HOME", &p(&home));
    e.set("PATH", &format!("{d}:{}", std::env::var("PATH").unwrap_or_default()));
    e.session("mp", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    hold(&e, "0");

    let pipe = p(&e.path("mcp.in"));
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    std::thread::scope(|scope| {
        let e = &e;
        let served = scope.spawn(|| in_pane(e, "0", &format!("{BIN} mcp <{pipe} >{d}/mcp.out")));
        let mut input = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
        let mut id = 0;
        // the text of a tool's result, and whether it failed
        let mut call = |tool: &str, arguments: &str| {
            id += 1;
            writeln!(input, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"{tool}\",\"arguments\":{arguments}}}}}").unwrap();
            let start = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},");
            let mut line = String::new();
            assert!(
                wait_until(Duration::from_secs(40), || {
                    line = e.read("mcp.out").lines().find(|l| l.starts_with(&start) && l.ends_with('}')).unwrap_or("").to_string();
                    !line.is_empty()
                }),
                "no answer to {tool} {arguments}"
            );
            let root = imux::jsonedit::parse(&line).expect("JSON");
            let text = root.member("result").and_then(|r| r.member("content")).and_then(|c| c.items()).and_then(|c| c[0].member("text")).and_then(|x| x.str()).unwrap_or("").to_string();
            (text, line.contains("\"isError\":true"))
        };

        let (text, failed) = call("open", "{}");
        let pane = text.strip_prefix("opened ").unwrap_or("").to_string();
        t.ok("a pane is opened", !failed && pane.starts_with('%'));
        assert!(e.ready(&pane, Duration::from_millis(500)));
        let (_, failed) = call("start_agent", &format!("{{\"name\":\"helper\",\"pane\":\"{pane}\",\"kind\":\"quit\"}}"));
        t.ok("the agent starts", !failed);

        t.section("without a wait");
        let (text, failed) = call("prompt_agent", "{\"pane\":\"helper\",\"text\":\"one\",\"wait\":false}");
        t.ok("it only sends", !failed && text == "sent");
        t.ok("and the text arrives", e.shows(&pane, "reply to one"));
        let (text, failed) = call("prompt_agent", "{\"pane\":\"helper\",\"text\":\"two\",\"wait\":false,\"timeout_seconds\":5}");
        t.ok("a time limit given with it is no error", !failed && text == "sent");
        assert!(e.shows(&pane, "reply to two"));

        t.section("a prompt that ends the agent");
        let (text, failed) = call("prompt_agent", "{\"pane\":\"helper\",\"text\":\"/exit\"}");
        t.ok("is a success that says so, with the screen", !failed && text.starts_with("sent, and the agent then exited\n") && text.contains("goodbye"));
        let (text, failed) = call("prompt_agent", &format!("{{\"pane\":\"{pane}\",\"text\":\"three\"}}"));
        t.ok("a prompt to a pane with no agent is still an error", failed && text.starts_with("agent_not_running:"));
        drop(input);
        let (code, _) = served.join().unwrap();
        t.ok("the server ends when its input does", code == 0);
    });
    e.kill_server();
    t.finish();
}
