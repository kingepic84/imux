//! `imux mcp`, the tool server Claude Code starts: run as a program in a pane, it answers the
//! protocol on its standard input and output; its tools open, run, read, wait, prompt and close
//! through the command line, so they have the rights of a program in that pane and no more
//! (command-from-panes, agent-control); text is typed as it is given; outside imux it offers
//! nothing; and it ends when its input does.
use crate::support::*;
use std::io::Write;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(40);

/// The client's side of a server whose input is a pipe and whose output is a file.
struct Talk<'a> {
    e: &'a Env,
    input: std::fs::File,
    id: u32,
}

impl Talk<'_> {
    /// Send one message and return the line that answers it.
    fn ask(&mut self, method: &str, params: &str) -> String {
        self.id += 1;
        let id = self.id;
        writeln!(self.input, "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}").unwrap();
        let start = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},");
        let mut found = String::new();
        assert!(
            wait_until(LONG, || {
                found = self.e.read("mcp.out").lines().find(|l| l.starts_with(&start) && l.ends_with('}')).unwrap_or("").to_string();
                !found.is_empty()
            }),
            "no answer to {method} {params}: {}",
            self.e.read("mcp.out")
        );
        found
    }

    /// Call a tool: the text of its result, and whether it failed.
    fn call(&mut self, tool: &str, arguments: &str) -> (String, bool) {
        let line = self.ask("tools/call", &format!("{{\"name\":\"{tool}\",\"arguments\":{arguments}}}"));
        let root = imux::jsonedit::parse(&line).expect("JSON");
        let result = root.member("result").expect("a result");
        let text = result.member("content").and_then(|c| c.items()).and_then(|c| c[0].member("text")).and_then(|t| t.str()).unwrap_or("").to_string();
        (text, line.contains("\"isError\":true"))
    }
}

#[test]
fn q_mcp() {
    let mut e = Env::new("qmcp");
    let mut t = Check::new("q_mcp");
    let d = p(&e.dir);
    let agent = e.write(
        "echo_agent.sh",
        "#!/bin/sh\nreport() { \"$BIN\" pane report-agent --source echo --agent echo --state \"$1\" >/dev/null 2>&1; }\nreport idle\nwhile IFS= read -r line; do\n  report working\n  printf 'reply to %s\\n' \"$line\"\n  report done\ndone\n",
    );
    std::fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let conf = e.write(
        "imux.conf",
        "set -g status off\nset -g default-size 200x50\nset -g agent-control on\nset -g restore-commands \"claude echo_agent.sh\"\nset -g agent-kind \"echo=echo_agent.sh\"\n",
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
    e.session("mc", "w");
    assert!(e.ready("%0", Duration::from_millis(500)));
    // a pane the user made, which a program in %0 may look for but not touch
    let users = e.out(&["split-window", "-d", "-P", "-F", "#{pane_id}", "-t", "%0"]);
    hold(&e, "0");

    let pipe = p(&e.path("mcp.in"));
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    std::thread::scope(|scope| {
        // the server runs as a program of pane %0, as one that Claude Code started there would
        let e = &e;
        let served = scope.spawn(|| in_pane(e, "0", &format!("{BIN} mcp <{pipe} >{d}/mcp.out")));
        let input = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
        let mut talk = Talk { e, input, id: 0 };

        t.section("the protocol");
        let hello = talk.ask("initialize", "{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{}}");
        t.ok("initialize names the server and the version asked for", hello.contains("\"name\":\"imux\"") && hello.contains("\"protocolVersion\":\"2025-06-18\""));
        let tools = talk.ask("tools/list", "{}");
        t.ok("the tools are listed", ["list", "read", "open", "run", "wait_output", "close", "start_agent", "prompt_agent", "wait_agent", "name_agent"].iter().all(|n| tools.contains(&format!("{{\"name\":\"{n}\""))));

        t.section("looking, opening, running");
        let (text, failed) = talk.call("list", "{}");
        t.ok("list marks its own pane", !failed && text.lines().any(|l| l.starts_with("%0 (you)  mc:0 w  ")));
        t.ok("and shows the other", text.lines().any(|l| l.starts_with(&format!("{users}  "))));
        let active = e.var("mc:", "#{pane_id}");
        let (text, failed) = talk.call("open", &format!("{{\"cwd\":\"{d}\"}}"));
        let pane = text.strip_prefix("opened ").unwrap_or("").to_string();
        t.ok("open answers with the new pane", !failed && pane.starts_with('%'));
        t.ok("the focus does not move", e.var("mc:", "#{pane_id}") == active);
        assert!(e.ready(&pane, Duration::from_millis(500)));
        t.ok("it starts in the directory asked for", e.var(&pane, "#{pane_current_path}").ends_with(d.trim_start_matches("/tmp")));
        let (text, failed) = talk.call("run", &format!("{{\"pane\":\"{pane}\",\"command\":\"echo \\\"two  spaces\\\"; echo DONE-$((1+1))\",\"wait_for\":\"^DONE-2$\"}}"));
        t.ok("run waits for the output and returns the screen", !failed && text.starts_with("matched: DONE-2\n") && text.contains("two  spaces"));
        let (text, failed) = talk.call("run", &format!("{{\"pane\":\"{pane}\",\"command\":\"--help\",\"wait_for\":\"help.*not found\"}}"));
        t.ok("a command that looks like a flag is typed as it is", !failed && text.contains("--help"));
        let (text, failed) = talk.call("read", &format!("{{\"pane\":\"{pane}\",\"lines\":50}}"));
        t.ok("read returns what the pane shows", !failed && text.contains("DONE-2"));
        let (text, failed) = talk.call("wait_output", &format!("{{\"pane\":\"{pane}\",\"text\":\"never-printed-text\",\"timeout_seconds\":1}}"));
        t.ok("a wait that times out says so and shows the pane", failed && text.starts_with("timeout:") && text.contains("DONE-2"));

        t.section("the limits of a program in a pane");
        let (text, failed) = talk.call("run", &format!("{{\"pane\":\"{users}\",\"command\":\"echo PWNED\"}}"));
        t.ok("typing into a pane it did not open is refused", failed && text.starts_with("permission_denied:"));
        let (text, failed) = talk.call("close", &format!("{{\"panes\":[\"{users}\"]}}"));
        t.ok("closing it is refused", failed && text.contains("not closed") && e.out(&["list-panes", "-a", "-F", "#{pane_id}"]).lines().any(|l| l == users));
        let (_, failed) = talk.call("read", &format!("{{\"pane\":\"{users}\"}}"));
        t.ok("reading it is refused, as for the command line", failed);
        t.ok("nothing was typed there", !e.capture(&users).contains("PWNED"));

        t.section("agents");
        let (text, failed) = talk.call("start_agent", &format!("{{\"name\":\"helper\",\"pane\":\"{pane}\",\"kind\":\"echo\"}}"));
        t.ok("start_agent waits until it is ready", !failed && text == format!("helper is ready in {pane} (idle)"));
        let (text, failed) = talk.call("prompt_agent", "{\"pane\":\"helper\",\"text\":\"--wait is only text\"}");
        t.ok("prompt_agent waits and returns the state and the screen", !failed && text.starts_with("state: done\n") && text.contains("reply to --wait is only text"));
        let (text, failed) = talk.call("wait_agent", "{\"pane\":\"helper\",\"until\":[\"done\"],\"timeout_seconds\":5}");
        t.ok("wait_agent answers with the state", !failed && text == "state: done");
        let (text, failed) = talk.call("name_agent", "{\"pane\":\"helper\",\"name\":\"second\"}");
        t.ok("name_agent renames", !failed && text == "named second");
        let (text, _) = talk.call("list", "{}");
        t.ok("list shows the agent and its name", text.contains("    agent echo: done, name \"second\""));
        e.run(&["set", "-g", "agent-control", "off"]);
        let (text, failed) = talk.call("prompt_agent", "{\"pane\":\"second\",\"text\":\"again\"}");
        t.ok("with agent-control off prompting is refused", failed && text.starts_with("permission_denied:") && text.contains("agent-control"));
        e.run(&["set", "-g", "command-from-panes", "off"]);
        let (text, failed) = talk.call("open", "{}");
        t.ok("with command-from-panes off nothing is opened", failed && text.contains("command-from-panes"));
        e.run(&["set", "-g", "command-from-panes", "spawned"]);

        t.section("closing, and the end");
        let (text, failed) = talk.call("close", &format!("{{\"panes\":[\"{pane}\"]}}"));
        t.ok("it closes the pane it opened", !failed && text == format!("closed {pane}"));
        t.ok("the pane is gone", !e.out(&["list-panes", "-a", "-F", "#{pane_id}"]).lines().any(|l| l == pane));
        drop(talk);
        let (code, _) = served.join().unwrap();
        t.ok("the server ends when its input does", code == 0);
    });

    t.section("outside imux");
    let r = e.run_in(&["mcp"], "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n");
    t.ok("there are no tools", r.code == 0 && r.out == "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"tools\":[]}}\n");
    t.ok("imux --help does not list the command", !e.run(&["--help"]).all().lines().any(|l| l.trim_start().starts_with("mcp ")));
    e.kill_server();
    t.finish();
}
