//! `imux setup`: put the manual, the agent skill, and the Claude Code plugin where they are read, if
//! they are not there yet.
//!
//! The texts are built into the binary, so what gets installed is the copy that matches this imux.
//! The plugin (`imux@imux`) holds the tool server's entry (`imux mcp`) and the hook, a script
//! (`examples/claude-hook.sh`) with the entries that call it. imux writes its files to a directory
//! of its own and has Claude Code register them with its own commands (`claude plugin ...`); it
//! never writes Claude Code's plugin records. It makes two changes to Claude Code's
//! `settings.json`, once the plugin is registered: the hooks that an earlier imux put there go (the
//! plugin replaces them), and one permission rule comes, for the tool that closes panes.
//! This is the only place imux writes outside its own state directory, and only when the user runs
//! it, or a Homebrew imux runs it the first time it is started after an install or an upgrade
//! (`set_up_after_install` in `main.rs`; Homebrew itself may not write there), which `IMUX_NO_SETUP`
//! stops.
//! A file that is a symlink is left alone (a dotfiles manager owns it), one that
//! differs from this imux's copy is brought up to date, and one that is the same is not touched.
//! The shell startup file gets one line, `eval "$(imux init zsh)"` (or the shell's own spelling),
//! added once at the end.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The manual, as shipped (`docs/imux.1`).
pub const MAN: &str = include_str!("../docs/imux.1");

/// The Claude Code hook script, as shipped (`examples/claude-hook.sh`).
pub const CLAUDE_HOOK: &str = include_str!("../examples/claude-hook.sh");

/// The file name of the hook script.
pub const CLAUDE_HOOK_NAME: &str = "imux-claude-hook.sh";

/// The marketplace imux offers its plugin to Claude Code through, which holds the one plugin of
/// the same name, and what Claude Code calls it.
pub const MARKETPLACE: &str = "imux";
pub const PLUGIN_ID: &str = "imux@imux";

/// The Claude Code plugin to write and register.
#[derive(Debug, Clone)]
pub struct ClaudePlugin {
    /// Where its files go: a marketplace that holds the plugin.
    pub source: PathBuf,
    /// Claude Code's directory, where hooks of an earlier imux may be.
    pub claude_dir: PathBuf,
    /// What Claude Code gets as `CLAUDE_CONFIG_DIR`: that directory when it is not `~/.claude`,
    /// and nothing (the variable is taken away) when it is.
    pub config_dir: Option<PathBuf>,
    /// With the hook: not with `--no-claude-hooks`, which leaves hooks as they are.
    pub hooks: bool,
    /// The Claude Code program, `claude`.
    pub program: PathBuf,
}

/// Where the plugin's files go: `$XDG_DATA_HOME/imux/claude-plugin`, else
/// `~/.local/share/imux/claude-plugin`. Both arguments are the values of the variables.
pub fn default_plugin_source(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    data_home(xdg_data_home, home).map(|base| base.join("imux/claude-plugin"))
}

/// `$XDG_DATA_HOME` when it is a whole path, else `~/.local/share`.
fn data_home(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    match (xdg_data_home, home) {
        (Some(x), _) if Path::new(x).is_absolute() => Some(PathBuf::from(x)),
        (_, Some(h)) if !h.is_empty() => Some(PathBuf::from(h).join(".local/share")),
        _ => None,
    }
}

/// Where Claude Code keeps its files (the skill, `settings.json`): the directory
/// `CLAUDE_CONFIG_DIR` names when it is set, else `~/.claude`. Claude Code itself reads everything
/// from there, so imux puts its files there too. An empty value counts as not set, and a relative
/// one is taken from the current directory. `None` when there is neither the variable nor a
/// home directory.
pub fn claude_dir_from(config_dir: Option<&std::ffi::OsStr>, home: Option<&std::ffi::OsStr>, cwd: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = config_dir.filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        return if dir.is_absolute() { Some(dir) } else { cwd.map(|c| c.join(dir)) };
    }
    home.filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".claude"))
}

/// [`claude_dir_from`] for this process: its environment and current directory.
pub fn claude_dir() -> Option<PathBuf> {
    claude_dir_from(std::env::var_os("CLAUDE_CONFIG_DIR").as_deref(), std::env::var_os("HOME").as_deref(), std::env::current_dir().ok().as_deref())
}

/// The shells `imux init` can print a line for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
}

impl Shell {
    /// The shell named by a program path or a name (`/bin/zsh`, `fish`); `None` for any other.
    pub fn named(text: &str) -> Option<Shell> {
        match text.rsplit('/').next().unwrap_or(text).trim_start_matches('-') {
            "zsh" => Some(Shell::Zsh),
            "bash" => Some(Shell::Bash),
            "fish" => Some(Shell::Fish),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Shell::Zsh => "zsh",
            Shell::Bash => "bash",
            Shell::Fish => "fish",
        }
    }

    /// The line the startup file gets.
    pub fn line(self) -> String {
        match self {
            Shell::Fish => "imux init fish | source".to_string(),
            other => format!("eval \"$(imux init {})\"", other.name()),
        }
    }
}

/// The startup file of `shell`: zsh reads `$ZDOTDIR/.zshrc` (else `~/.zshrc`), fish
/// `$XDG_CONFIG_HOME/fish/config.fish` (else `~/.config/fish/config.fish`), and bash `~/.bashrc`,
/// or `~/.bash_profile` when only that one exists. `exists` says whether a path is there.
pub fn rc_file(shell: Shell, home: &Path, zdotdir: Option<&str>, xdg_config_home: Option<&str>, exists: &dyn Fn(&Path) -> bool) -> PathBuf {
    match shell {
        Shell::Zsh => match zdotdir {
            Some(dir) if Path::new(dir).is_absolute() => PathBuf::from(dir).join(".zshrc"),
            _ => home.join(".zshrc"),
        },
        Shell::Fish => match xdg_config_home {
            Some(dir) if Path::new(dir).is_absolute() => PathBuf::from(dir).join("fish/config.fish"),
            _ => home.join(".config/fish/config.fish"),
        },
        Shell::Bash => {
            let rc = home.join(".bashrc");
            let profile = home.join(".bash_profile");
            if !exists(&rc) && exists(&profile) { profile } else { rc }
        }
    }
}

/// The shell line to add, and the file to add it to.
#[derive(Debug, Clone)]
pub struct ShellRc {
    pub shell: Shell,
    pub path: PathBuf,
}

/// What `imux setup` was asked to do.
#[derive(Debug, Default)]
pub struct Plan {
    pub man: Option<PathBuf>,
    /// A manpage that came with this binary (see `bundled_manpage`). When the destination is not
    /// there yet, the manpage step then does nothing and says nothing.
    pub man_present: Option<PathBuf>,
    pub skill: Option<PathBuf>,
    pub claude: Option<ClaudePlugin>,
    pub shell: Option<ShellRc>,
    /// The user's shell, when `imux init` has no line for it: said in the report, nothing added.
    pub unsupported_shell: Option<String>,
}

/// What happened to one file.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Installed,
    Appended,
    Updated,
    Unchanged,
    Skipped(&'static str),
}

/// Where the manual goes by default: `$XDG_DATA_HOME/man/man1/imux.1`, else
/// `~/.local/share/man/man1/imux.1`. Both arguments are the values of the variables.
pub fn default_man_path(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    data_home(xdg_data_home, home).map(|base| base.join("man/man1/imux.1"))
}

/// The manpage that was installed together with the binary `exe`, if there is one. A package puts
/// the binary at `<prefix>/bin/imux` and the page at `<prefix>/share/man/man1/imux.1`, which is what
/// Homebrew and the distributions do; a symlink to the binary is followed, since Homebrew links
/// `bin/imux` into its Cellar.
pub fn bundled_manpage(exe: &Path) -> Option<PathBuf> {
    let exe = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
    let prefix = exe.parent()?.parent()?;
    ["share/man/man1/imux.1", "share/man/man1/imux.1.gz", "man/man1/imux.1", "man/man1/imux.1.gz"]
        .iter()
        .map(|rel| prefix.join(rel))
        .find(|p| p.is_file())
}

/// Add `line` at the end of the startup file `path`, once: a file that already mentions `imux init`
/// is left as it is. The file is created when it is not there.
pub fn add_line(path: &Path, line: &str) -> io::Result<Outcome> {
    let existing = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => return Ok(Outcome::Skipped("it is a symlink")),
        Ok(meta) if !meta.is_file() => return Ok(Outcome::Skipped("it is not a regular file")),
        Ok(_) => Some(std::fs::read_to_string(path)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if existing.as_deref().is_some_and(|text| text.contains("imux init")) {
        return Ok(Outcome::Unchanged);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = existing.clone().unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str("# imux: shell integration, added by imux setup\n");
    text.push_str(line);
    text.push('\n');
    let dir = path.parent().ok_or_else(|| io::Error::other("no directory to write in"))?;
    let tmp = dir.join(format!(".imux-setup-{}.tmp", std::process::id()));
    std::fs::write(&tmp, &text)?;
    if let Ok(meta) = std::fs::metadata(path) {
        // Keep the file's mode: a startup file may be private.
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(Outcome::Appended)
}

/// Put `text` at `path` unless it is already there. The write goes through a temporary file in the
/// same directory, so a reader never sees half a file.
pub fn put(path: &Path, text: &str) -> io::Result<Outcome> {
    let was = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => return Ok(Outcome::Skipped("it is a symlink")),
        Ok(meta) if !meta.is_file() => return Ok(Outcome::Skipped("it is not a regular file")),
        Ok(_) => Some(std::fs::read(path)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if was.as_deref() == Some(text.as_bytes()) {
        return Ok(Outcome::Unchanged);
    }
    let dir = path.parent().ok_or_else(|| io::Error::other("no directory to write in"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".imux-setup-{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(if was.is_some() { Outcome::Updated } else { Outcome::Installed })
}

/// A path as a word of a shell command, quoted when it needs it.
fn quoted(path: &Path) -> String {
    let text = path.display().to_string();
    if text.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) { text } else { format!("\"{}\"", text.replace('"', "\\\"")) }
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What tells Claude Code to start `imux mcp`. The program is named without a directory, as the
/// hook script names it, so that an upgrade that moves the binary (Homebrew does) changes nothing.
pub const MCP_CONFIG: &str = "{\n  \"mcpServers\": {\n    \"imux\": { \"command\": \"imux\", \"args\": [\"mcp\"] }\n  }\n}\n";

/// The plugin's hooks: the way back to the conversation, at the start of a session and with every
/// prompt (see the script). Claude Code puts the plugin's own directory in place of the variable.
pub const HOOKS_CONFIG: &str = r#"{
  "hooks": {
    "SessionStart": [
      { "hooks": [{ "type": "command", "command": "sh \"${CLAUDE_PLUGIN_ROOT}/hooks/imux-claude-hook.sh\" resume" }] }
    ],
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "sh \"${CLAUDE_PLUGIN_ROOT}/hooks/imux-claude-hook.sh\" prompt" }] }
    ]
  }
}
"#;

/// The events imux has put hooks on.
pub const HOOK_EVENTS: [&str; 2] = ["SessionStart", "UserPromptSubmit"];

/// The one tool `setup` allows without a question: closing a pane, which Claude Code's auto mode
/// otherwise refuses. imux itself still limits it to the panes the caller opened
/// (`command-from-panes`).
pub const CLOSE_RULE: &str = "mcp__plugin_imux_imux__close";

/// The permission rules that speak for `CLOSE_RULE`: itself, and the ones for all of the plugin's
/// tools.
const CLOSE_COVERING: [&str; 3] = [CLOSE_RULE, "mcp__plugin_imux_imux__*", "mcp__plugin_imux_imux"];

const ABOUT: &str = "Tools and hooks for agents in the panes of the imux terminal multiplexer";

/// The files of the plugin, as paths under its source directory and their text. Without `hooks`
/// the hook's two files are left out.
pub fn plugin_files(hooks: bool) -> Vec<(&'static str, String)> {
    let about = json_string(ABOUT);
    let mut files = vec![
        (
            ".claude-plugin/marketplace.json",
            format!(
                "{{\n  \"name\": \"{MARKETPLACE}\",\n  \"description\": {about},\n  \"owner\": {{ \"name\": \"imux\" }},\n  \"plugins\": [{{ \"name\": \"imux\", \"source\": \"./plugin\", \"description\": {about} }}]\n}}\n"
            ),
        ),
        (
            "plugin/.claude-plugin/plugin.json",
            format!(
                "{{\n  \"name\": \"imux\",\n  \"version\": {},\n  \"description\": {about},\n  \"author\": {{ \"name\": \"imux\" }}\n}}\n",
                json_string(env!("CARGO_PKG_VERSION"))
            ),
        ),
        ("plugin/.mcp.json", MCP_CONFIG.to_string()),
    ];
    if hooks {
        files.push(("plugin/hooks/hooks.json", HOOKS_CONFIG.to_string()));
        files.push(("plugin/hooks/imux-claude-hook.sh", CLAUDE_HOOK.to_string()));
    }
    files
}

/// Whether a command of a hook in `settings.json` is one that imux put there: the script named
/// with `~` (0.2.0 to 0.3.1) or by its whole path `script` (0.3.2), and the inline commands and
/// the script of the instructions before that. A command that names the script in some other way
/// (a copy of the person's own, say) is theirs.
pub fn is_imux_hook(command: &str, script: &Path) -> bool {
    if command.contains(CLAUDE_HOOK_NAME) {
        let reference = quoted(script);
        command.starts_with("sh ~/") || ["session", "resume"].iter().any(|what| command == format!("sh {reference} {what}"))
    } else {
        ["imux agent name", "imux-agent-name.sh", "--source claude-hook"].iter().any(|old| command.contains(old))
    }
}

/// Why Claude Code did not do what it was asked.
enum Refused {
    NotFound,
    Failed(String),
}

/// How long one command of Claude Code may take.
const CLAUDE_TIMEOUT: Duration = Duration::from_secs(60);

/// Run Claude Code with `args`, without a terminal to ask anything on.
fn run_claude(plugin: &ClaudePlugin, args: &[&str]) -> Result<(), Refused> {
    let mut command = Command::new(&plugin.program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    match &plugin.config_dir {
        Some(dir) => command.env("CLAUDE_CONFIG_DIR", dir),
        None => command.env_remove("CLAUDE_CONFIG_DIR"),
    };
    let mut child = command.spawn().map_err(|e| if e.kind() == io::ErrorKind::NotFound { Refused::NotFound } else { Refused::Failed(e.to_string()) })?;
    // read as it runs, so that a talkative command never waits for a full pipe
    fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut text);
            }
            String::from_utf8_lossy(&text).into_owned()
        })
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let until = Instant::now() + CLAUDE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Refused::Failed(format!("it did not finish in {} seconds", CLAUDE_TIMEOUT.as_secs())));
            }
            Err(e) => return Err(Refused::Failed(e.to_string())),
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        return Ok(());
    }
    let said = err.lines().chain(out.lines()).map(|l| crate::sanitize::clean(l.trim())).find(|l| !l.is_empty());
    Err(Refused::Failed(said.unwrap_or_else(|| format!("it ended with {status}"))))
}

/// Write the plugin's files and have Claude Code register it, which also turns it on again when it
/// was off; then bring its settings up to date (see `update_settings`). When Claude Code is not
/// there or refuses, the commands to run are printed and the settings stay as they are.
fn install_claude(plugin: &ClaudePlugin) -> io::Result<String> {
    let mut outcomes = Vec::new();
    for (name, text) in plugin_files(plugin.hooks) {
        let path = plugin.source.join(name);
        let outcome = put(&path, &text).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        if matches!(outcome, Outcome::Skipped(_)) {
            return Ok(line("claude plugin", &path, &outcome));
        }
        outcomes.push(outcome);
    }
    let outcome = if outcomes.iter().all(|o| *o == Outcome::Unchanged) {
        Outcome::Unchanged
    } else if outcomes.iter().all(|o| *o == Outcome::Installed) {
        Outcome::Installed
    } else {
        Outcome::Updated
    };
    let mut report = line("claude plugin", &plugin.source, &outcome);
    // the settings as they are before Claude Code writes to them, for the copy that is kept
    let before = std::fs::read_to_string(plugin.claude_dir.join("settings.json")).ok();
    let source = plugin.source.display().to_string();
    let registered = run_claude(plugin, &["plugin", "marketplace", "add", &source]).and_then(|()| run_claude(plugin, &["plugin", "install", PLUGIN_ID]));
    if let Err(why) = registered {
        let why = match why {
            Refused::NotFound => format!("{} was not found", plugin.program.display()),
            Refused::Failed(said) => said,
        };
        report.push_str(&format!(
            "claude plugin: not registered with Claude Code ({why}); to register it, run:\n  claude plugin marketplace add {}\n  claude plugin install {PLUGIN_ID}\n",
            quoted(&plugin.source)
        ));
        return Ok(report);
    }
    report.push_str(&format!("claude plugin: {PLUGIN_ID} is installed and on; Claude Code sessions started from now on have it (/reload-plugins in a running one)\n"));
    report.push_str(&update_settings(plugin, before.as_deref())?);
    Ok(report)
}

/// What `settings.json` needs once the plugin is registered, with every other byte kept: the hooks
/// of an earlier imux go (the plugin replaces them; not with `--no-claude-hooks`), and the rule
/// that allows `CLOSE_RULE` comes, unless the person has a rule that denies it or asks about it.
/// The old script is removed when nothing calls it any more. `before` is the file as it was when
/// setup began.
fn update_settings(plugin: &ClaudePlugin, before: Option<&str>) -> io::Result<String> {
    use crate::jsonedit::Allow;
    let claude = &plugin.claude_dir;
    let script = claude.join(CLAUDE_HOOK_NAME);
    let settings = claude.join("settings.json");
    let named = |path: &Path, e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
    let meta = match std::fs::symlink_metadata(&settings) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(named(&settings, e)),
    };
    // a file that cannot be read as text is left to the person, like one that is not strict JSON
    let text = match &meta {
        Some(_) => std::fs::read_to_string(&settings).ok(),
        None => Some(String::new()),
    };
    let mut report = String::new();
    let mut changed = text.clone().unwrap_or_default();
    let (mut hooks, mut allowed) = (0, false);
    // what has to be done by hand when the file cannot be changed
    let mut left: Vec<String> = Vec::new();
    let signs = [CLAUDE_HOOK_NAME, "imux agent name", "imux-agent-name.sh", "claude-hook"];
    if plugin.hooks && signs.iter().any(|sign| changed.contains(sign)) {
        match crate::jsonedit::remove_hooks(&changed, &HOOK_EVENTS, &|command| is_imux_hook(command, &script)) {
            Ok(removed) => (changed, hooks) = (removed.text, removed.hooks),
            Err(why) => report.push_str(&format!(
                "claude hooks: left {} alone, it could not be changed safely ({why}); the plugin has the hooks now, so take imux's out of it yourself\n",
                settings.display()
            )),
        }
    }
    let empty = if changed.trim().is_empty() { "{}\n" } else { changed.as_str() };
    match text.is_some().then(|| crate::jsonedit::allow(empty, CLOSE_RULE, &CLOSE_COVERING)) {
        Some(Ok(Allow::Added(with))) => (changed, allowed) = (with, true),
        Some(Ok(Allow::Already)) => {}
        Some(Ok(Allow::Kept(list))) => report.push_str(&format!("claude permissions: {} speaks for {CLOSE_RULE} under permissions.{list}; left as it is\n", settings.display())),
        Some(Err(why)) => left.push(format!("it could not be changed safely ({why})")),
        None => left.push("it cannot be read".to_string()),
    }
    if meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) && (hooks > 0 || allowed) {
        if hooks > 0 {
            report.push_str(&format!("claude hooks: left {} alone, it is a symlink; the plugin has the hooks now, so take imux's out of it yourself\n", settings.display()));
        }
        if allowed {
            left.push("it is a symlink".to_string());
        }
        (hooks, allowed) = (0, false);
    }
    for why in left {
        report.push_str(&format!("claude permissions: left {} alone, {why}; to close panes without a question, add \"{CLOSE_RULE}\" to its permissions.allow yourself\n", settings.display()));
    }
    if hooks > 0 || allowed {
        // the file as it was is kept once: a later run must not replace the first copy
        let backup = PathBuf::from(format!("{}.imux-backup", settings.display()));
        // there is nothing of the person's to keep when setup began without the file
        if let Some(before) = before
            && !backup.exists()
        {
            // `copy` keeps the mode of the file; its text is then the one from before setup
            std::fs::copy(&settings, &backup).map_err(|e| named(&backup, e))?;
            std::fs::write(&backup, before).map_err(|e| named(&backup, e))?;
        }
        let kept = if backup.exists() { format!("; the file as it was is kept as {}", backup.display()) } else { String::new() };
        if meta.is_some() {
            write_replacing(&settings, &changed).map_err(|e| named(&settings, e))?;
        } else {
            put(&settings, &changed).map_err(|e| named(&settings, e))?;
        }
        if hooks > 0 {
            report.push_str(&format!(
                "claude hooks: took {hooks} hook{} of imux's own out of {} (the plugin has them now){kept}\n",
                if hooks == 1 { "" } else { "s" },
                settings.display()
            ));
        }
        if allowed {
            report.push_str(&format!(
                "claude permissions: allowed {CLOSE_RULE} in {}, so closing a pane is not asked about (move the rule to permissions.ask to be asked){}\n",
                settings.display(),
                if hooks > 0 { "" } else { kept.as_str() }
            ));
        }
    }
    // only a plain file that starts as imux's script does, and that no settings file names
    let ours = plugin.hooks
        && std::fs::symlink_metadata(&script).is_ok_and(|m| m.is_file())
        && std::fs::read_to_string(&script).is_ok_and(|t| t.starts_with("#!/bin/sh\n# Claude Code hook for imux"));
    let called = ["settings.json", "settings.local.json"].iter().any(|f| std::fs::read(claude.join(f)).is_ok_and(|t| String::from_utf8_lossy(&t).contains(CLAUDE_HOOK_NAME)));
    if ours && !called {
        std::fs::remove_file(&script).map_err(|e| named(&script, e))?;
        report.push_str(&format!("claude hooks: removed {}, which nothing calls now\n", script.display()));
    }
    Ok(report)
}

/// Replace the file at `path` with `text` in one step, keeping its mode (settings may be private).
fn write_replacing(path: &Path, text: &str) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no directory to write in"))?;
    let tmp = dir.join(format!(".imux-setup-{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn line(what: &str, path: &Path, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Installed => format!("{what}: installed {}\n", path.display()),
        Outcome::Appended => format!("{what}: added to {}\n", path.display()),
        Outcome::Updated => format!("{what}: updated {}\n", path.display()),
        Outcome::Unchanged => format!("{what}: already installed {}\n", path.display()),
        Outcome::Skipped(why) => format!("{what}: left {} alone, {why}\n", path.display()),
    }
}

/// Do the plan and report, one line per file. The first failure stops it.
pub fn run(plan: &Plan) -> io::Result<String> {
    let mut report = String::new();
    // A manpage that came with the binary is already where man looks: there is nothing to do or say.
    let man_there = plan.man_present.is_some() && std::fs::symlink_metadata(plan.man.as_deref().unwrap_or(Path::new(""))).is_err();
    if let Some(path) = plan.man.as_ref().filter(|_| !man_there) {
        let outcome = put(path, MAN).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        report.push_str(&line("manual", path, &outcome));
        if matches!(outcome, Outcome::Installed | Outcome::Updated)
            && let Some(root) = path.parent().and_then(Path::parent).and_then(Path::parent)
        {
            report.push_str(&format!("  read it with: man imux  (if man does not find it, add {} to MANPATH)\n", root.join("man").display()));
        }
    }
    if let Some(path) = &plan.skill {
        let outcome = put(path, crate::skill::TEXT).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        report.push_str(&line("skill", path, &outcome));
    }
    if let Some(plugin) = &plan.claude {
        report.push_str(&install_claude(plugin)?);
    }
    if let Some(name) = &plan.unsupported_shell {
        report.push_str(&format!("shell: nothing added: imux init has a line for zsh, bash and fish, not for {name}\n"));
    }
    if let Some(rc) = &plan.shell {
        let line = rc.shell.line();
        let outcome = add_line(&rc.path, &line).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", rc.path.display())))?;
        report.push_str(&match outcome {
            Outcome::Appended => format!("shell: added to {}: {line}\n  open a new terminal, or run: {line}\n", rc.path.display()),
            Outcome::Unchanged => format!("shell: already set up in {}\n", rc.path.display()),
            Outcome::Skipped(why) => format!("shell: left {} alone, {why}; add this line to it yourself: {line}\n", rc.path.display()),
            other => line_for(&other, &rc.path),
        });
    }
    Ok(report)
}

fn line_for(outcome: &Outcome, path: &Path) -> String {
    line("shell", path, outcome)
}

/// Kept in the state directory by `imux setup` when it has run: nothing is left to remind of.
pub const DONE_MARKER: &str = "setup-done";
/// Kept in the state directory when the reminder was shown: the version of imux it was shown by.
pub const SEEN_MARKER: &str = "setup-hint-seen";

/// Where imux setup has not been finished, if it can say: the startup file of the user's shell
/// when it has no `imux init` line. Nothing is said (`None`) when the person turned the reminder
/// off (`IMUX_NO_SETUP_HINT` set to anything but empty or 0), when `imux setup` has run before
/// (the marker is in the state directory, also with `--no-shell`), when the shell is one that
/// `imux init` has no line for, when the startup file is a symlink or not a regular file (setup
/// leaves those alone, so a reminder could never be answered), and whenever it cannot tell. `env`
/// reads an environment variable.
pub fn unfinished(env: &dyn Fn(&str) -> Option<String>, state_dir: Option<&Path>) -> Option<PathBuf> {
    if env("IMUX_NO_SETUP_HINT").is_some_and(|v| !v.is_empty() && v != "0") {
        return None;
    }
    if state_dir.is_some_and(|d| d.join(DONE_MARKER).exists()) {
        return None;
    }
    let home = env("HOME").filter(|h| !h.is_empty())?;
    let shell = Shell::named(&env("SHELL")?)?;
    let rc = rc_file(shell, Path::new(&home), env("ZDOTDIR").as_deref(), env("XDG_CONFIG_HOME").as_deref(), &|p| p.exists());
    match std::fs::symlink_metadata(&rc) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => None,
        Ok(_) => match std::fs::read_to_string(&rc) {
            Ok(text) if text.contains("imux init") => None,
            Ok(_) => Some(rc),
            Err(_) => None,
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(rc),
        Err(_) => None,
    }
}

/// Write the marker that says `imux setup` has run. Best effort: a state directory that cannot be
/// written only means the reminder may come again.
pub fn mark_done(state_dir: &Path) {
    if std::fs::create_dir_all(state_dir).is_ok() {
        let _ = std::fs::write(state_dir.join(DONE_MARKER), format!("{}\n", env!("CARGO_PKG_VERSION")));
    }
}

/// Whether the reminder was shown already by this version of imux.
pub fn seen_by_this_version(state_dir: &Path) -> bool {
    std::fs::read_to_string(state_dir.join(SEEN_MARKER)).is_ok_and(|v| v.trim() == env!("CARGO_PKG_VERSION"))
}

/// Remember that this version showed the reminder.
pub fn mark_seen(state_dir: &Path) {
    if std::fs::create_dir_all(state_dir).is_ok() {
        let _ = std::fs::write(state_dir.join(SEEN_MARKER), format!("{}\n", env!("CARGO_PKG_VERSION")));
    }
}

/// The rc file as the reminder names it: `~/.zshrc` under the home directory.
pub fn shown_path(rc: &Path, home: Option<&str>) -> String {
    match home.and_then(|h| rc.strip_prefix(h).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => rc.display().to_string(),
    }
}

/// What `imux doctor` says about setup: one line, whatever the state.
pub fn doctor_line(env: &dyn Fn(&str) -> Option<String>, state_dir: Option<&Path>) -> (String, String) {
    let text = if state_dir.is_some_and(|d| d.join(DONE_MARKER).exists()) {
        "imux setup has been run".to_string()
    } else if let Some(shell) = env("SHELL").as_deref().and_then(Shell::named) {
        let home = env("HOME");
        let rc = rc_file(shell, Path::new(home.as_deref().unwrap_or("")), env("ZDOTDIR").as_deref(), env("XDG_CONFIG_HOME").as_deref(), &|p| p.exists());
        let shown = shown_path(&rc, home.as_deref());
        match std::fs::read_to_string(&rc) {
            Ok(text) if text.contains("imux init") => format!("the shell line is in {shown}"),
            _ => format!("not finished: {shown} has no imux init line (run imux setup)"),
        }
    } else {
        "imux init has no line for your shell, so there is nothing to add to it".to_string()
    };
    ("setup".to_string(), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("imux-setup-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_manual_is_the_shipped_file() {
        assert!(MAN.starts_with(".\\\"") || MAN.contains(".TH"), "it is a man page");
        let on_disk = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/imux.1")).unwrap();
        assert_eq!(on_disk, MAN);
    }

    #[test]
    fn the_default_manual_path_follows_xdg_then_home() {
        assert_eq!(default_man_path(Some("/x/data"), Some("/h")), Some(PathBuf::from("/x/data/man/man1/imux.1")));
        assert_eq!(default_man_path(None, Some("/h")), Some(PathBuf::from("/h/.local/share/man/man1/imux.1")));
        assert_eq!(default_man_path(Some("relative"), Some("/h")), Some(PathBuf::from("/h/.local/share/man/man1/imux.1")), "a relative XDG value is ignored");
        assert_eq!(default_man_path(None, Some("")), None);
        assert_eq!(default_man_path(None, None), None);
    }

    #[test]
    fn a_missing_file_is_installed_with_its_directories_then_left_alone() {
        let dir = scratch("install");
        let path = dir.join("a/b/c/file");
        assert_eq!(put(&path, "one").unwrap(), Outcome::Installed);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        assert_eq!(put(&path, "one").unwrap(), Outcome::Unchanged);
        let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temporary file stays behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_differs_is_brought_up_to_date() {
        let dir = scratch("update");
        let path = dir.join("file");
        std::fs::write(&path, "old").unwrap();
        assert_eq!(put(&path, "new").unwrap(), Outcome::Updated);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_symlink_and_a_directory_are_left_alone() {
        let dir = scratch("links");
        let target = dir.join("target");
        std::fs::write(&target, "mine").unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(matches!(put(&link, "imux").unwrap(), Outcome::Skipped(_)));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "mine", "what the link points at is not written");
        let sub = dir.join("sub");
        std::fs::create_dir(&sub).unwrap();
        assert!(matches!(put(&sub, "imux").unwrap(), Outcome::Skipped(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plan_installs_what_it_names_and_reports_each_file() {
        let dir = scratch("plan");
        let plan = Plan { man: Some(dir.join("share/man/man1/imux.1")), skill: Some(dir.join("skills/imux/SKILL.md")), ..Plan::default() };
        let first = run(&plan).unwrap();
        assert!(first.contains("manual: installed") && first.contains("skill: installed"), "{first}");
        assert!(first.contains("MANPATH"), "the first install says how to read it");
        assert_eq!(std::fs::read_to_string(plan.skill.as_ref().unwrap()).unwrap(), crate::skill::TEXT);
        let second = run(&plan).unwrap();
        assert!(second.contains("manual: already installed") && second.contains("skill: already installed"), "{second}");
        assert!(!second.contains("MANPATH"));
        let only_skill = Plan { skill: plan.skill.clone(), ..Plan::default() };
        assert!(!run(&only_skill).unwrap().contains("manual"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failure_names_the_file() {
        let dir = scratch("fail");
        let blocker = dir.join("file");
        std::fs::write(&blocker, "x").unwrap();
        let plan = Plan { man: Some(blocker.join("under/imux.1")), ..Plan::default() };
        let err = run(&plan).unwrap_err();
        assert!(err.to_string().contains("imux.1"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_shell_is_told_from_its_name_and_gets_its_own_line() {
        assert_eq!(Shell::named("/bin/zsh"), Some(Shell::Zsh));
        assert_eq!(Shell::named("/opt/homebrew/bin/fish"), Some(Shell::Fish));
        assert_eq!(Shell::named("-bash"), Some(Shell::Bash), "a login shell's name");
        assert_eq!(Shell::named("/usr/bin/nu"), None);
        assert_eq!(Shell::named(""), None);
        assert_eq!(Shell::Zsh.line(), "eval \"$(imux init zsh)\"");
        assert_eq!(Shell::Bash.line(), "eval \"$(imux init bash)\"");
        assert_eq!(Shell::Fish.line(), "imux init fish | source");
    }

    #[test]
    fn each_shell_has_its_startup_file() {
        let home = Path::new("/h");
        let none = |_: &Path| false;
        assert_eq!(rc_file(Shell::Zsh, home, None, None, &none), PathBuf::from("/h/.zshrc"));
        assert_eq!(rc_file(Shell::Zsh, home, Some("/z"), None, &none), PathBuf::from("/z/.zshrc"));
        assert_eq!(rc_file(Shell::Zsh, home, Some("rel"), None, &none), PathBuf::from("/h/.zshrc"), "a relative ZDOTDIR is ignored");
        assert_eq!(rc_file(Shell::Fish, home, None, None, &none), PathBuf::from("/h/.config/fish/config.fish"));
        assert_eq!(rc_file(Shell::Fish, home, None, Some("/x"), &none), PathBuf::from("/x/fish/config.fish"));
        assert_eq!(rc_file(Shell::Bash, home, None, None, &none), PathBuf::from("/h/.bashrc"));
        let only_profile = |p: &Path| p == Path::new("/h/.bash_profile");
        assert_eq!(rc_file(Shell::Bash, home, None, None, &only_profile), PathBuf::from("/h/.bash_profile"));
        let both = |_: &Path| true;
        assert_eq!(rc_file(Shell::Bash, home, None, None, &both), PathBuf::from("/h/.bashrc"));
    }

    #[test]
    fn the_line_is_added_once_at_the_end_and_the_rest_is_kept() {
        let dir = scratch("rc");
        let path = dir.join("sub/.zshrc");
        let line = Shell::Zsh.line();
        assert_eq!(add_line(&path, &line).unwrap(), Outcome::Appended, "a missing file is created");
        let first = std::fs::read_to_string(&path).unwrap();
        assert!(first.ends_with(&format!("{line}\n")), "{first}");
        assert_eq!(add_line(&path, &line).unwrap(), Outcome::Unchanged);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);

        let theirs = dir.join("theirs");
        std::fs::write(&theirs, "export A=1").unwrap();
        assert_eq!(add_line(&theirs, &line).unwrap(), Outcome::Appended);
        let text = std::fs::read_to_string(&theirs).unwrap();
        assert!(text.starts_with("export A=1\n"), "their text comes first, with its line ended: {text}");
        assert!(text.ends_with(&format!("{line}\n")));

        let had = dir.join("had");
        std::fs::write(&had, "eval \"$(imux init bash)\"\n").unwrap();
        assert_eq!(add_line(&had, &line).unwrap(), Outcome::Unchanged, "any imux init line counts");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_startup_file_keeps_its_mode_and_a_symlink_is_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("rcmode");
        let path = dir.join("rc");
        std::fs::write(&path, "x\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        add_line(&path, "imux init zsh").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let target = dir.join("target");
        std::fs::write(&target, "mine\n").unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(matches!(add_line(&link, "imux init zsh").unwrap(), Outcome::Skipped(_)));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "mine\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_report_says_what_was_added_and_what_could_not_be() {
        let dir = scratch("rcreport");
        let rc = ShellRc { shell: Shell::Fish, path: dir.join("config.fish") };
        let plan = Plan { shell: Some(rc.clone()), ..Plan::default() };
        let first = run(&plan).unwrap();
        assert!(first.contains("shell: added to") && first.contains("imux init fish | source"), "{first}");
        assert!(run(&plan).unwrap().contains("shell: already set up"));
        let other = Plan { unsupported_shell: Some("/usr/bin/nu".into()), ..Plan::default() };
        assert!(run(&other).unwrap().contains("not for /usr/bin/nu"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_manpage_next_to_the_binary_is_found_through_a_symlink() {
        let dir = scratch("bundled");
        std::fs::create_dir_all(dir.join("keg/bin")).unwrap();
        std::fs::create_dir_all(dir.join("keg/share/man/man1")).unwrap();
        std::fs::create_dir_all(dir.join("prefix/bin")).unwrap();
        std::fs::write(dir.join("keg/bin/imux"), "x").unwrap();
        assert_eq!(bundled_manpage(&dir.join("keg/bin/imux")), None, "no page, nothing found");
        std::fs::write(dir.join("keg/share/man/man1/imux.1"), ".TH IMUX 1\n").unwrap();
        let found = bundled_manpage(&dir.join("keg/bin/imux")).expect("found next to the binary");
        assert!(found.ends_with("keg/share/man/man1/imux.1"), "{}", found.display());
        std::os::unix::fs::symlink(dir.join("keg/bin/imux"), dir.join("prefix/bin/imux")).unwrap();
        assert!(bundled_manpage(&dir.join("prefix/bin/imux")).is_some(), "a symlink to the binary is followed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_manpage_that_came_with_the_binary_is_skipped_without_a_word() {
        let dir = scratch("present");
        let dest = dir.join("home/.local/share/man/man1/imux.1");
        let plan = Plan { man: Some(dest.clone()), man_present: Some(dir.join("elsewhere/imux.1")), skill: Some(dir.join("skills/imux/SKILL.md")), ..Plan::default() };
        let report = run(&plan).unwrap();
        assert!(!report.contains("manual") && !report.contains("MANPATH"), "{report}");
        assert!(!dest.exists(), "nothing was written");
        assert!(report.contains("skill: installed"), "the other steps still run: {report}");
        // a copy of our own that is already there is still kept up to date
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(&dest, "old").unwrap();
        assert!(run(&plan).unwrap().contains("manual: updated"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A plan for the plugin alone, in `dir`, with `true` standing in for Claude Code (it takes
    /// every command).
    fn hooks_in(dir: &Path) -> Plan {
        let plugin = ClaudePlugin { source: dir.join("share/claude-plugin"), claude_dir: dir.join("home/.claude"), config_dir: None, hooks: true, program: "true".into() };
        Plan { claude: Some(plugin), ..Plan::default() }
    }

    /// The same with another program in Claude Code's place.
    fn with_program(dir: &Path, program: &str) -> Plan {
        let mut plan = hooks_in(dir);
        plan.claude.as_mut().unwrap().program = program.into();
        plan
    }

    /// `settings.json` as imux 0.3.2 wrote it, with a setting of the person's own.
    fn settings_of_before(claude: &Path) -> String {
        let script = claude.join(CLAUDE_HOOK_NAME);
        format!(
            "{{\n  \"permissions\": {{ \"allow\": [\"Bash(ls)\"] }},\n  \"hooks\": {{\n    \"SessionStart\": [\n      {{ \"hooks\": [{{ \"type\": \"command\", \"command\": \"sh {0} session\" }}, {{ \"type\": \"command\", \"command\": \"sh {0} resume\" }}] }}\n    ],\n    \"UserPromptSubmit\": [\n      {{ \"hooks\": [{{ \"type\": \"command\", \"command\": \"sh {0} session\" }}] }}\n    ]\n  }}\n}}\n",
            script.display()
        )
    }

    #[test]
    fn the_plugin_holds_the_shipped_script_and_only_the_close_rule_goes_into_the_settings() {
        let on_disk = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/claude-hook.sh")).unwrap();
        assert_eq!(on_disk, CLAUDE_HOOK);
        let dir = scratch("claude-new");
        let report = run(&hooks_in(&dir)).unwrap();
        let source = dir.join("share/claude-plugin");
        let read = |name: &str| std::fs::read_to_string(source.join(name)).unwrap();
        assert_eq!(read("plugin/hooks/imux-claude-hook.sh"), CLAUDE_HOOK);
        assert!(report.contains("claude plugin: installed") && report.contains("imux@imux is installed and on"), "{report}");
        let market = crate::jsonedit::parse(&read(".claude-plugin/marketplace.json")).unwrap();
        assert_eq!(market.member("name").and_then(crate::jsonedit::Node::str), Some(MARKETPLACE));
        let manifest = crate::jsonedit::parse(&read("plugin/.claude-plugin/plugin.json")).unwrap();
        assert_eq!(manifest.member("name").and_then(crate::jsonedit::Node::str), Some("imux"));
        assert_eq!(manifest.member("version").and_then(crate::jsonedit::Node::str), Some(env!("CARGO_PKG_VERSION")));
        assert!(crate::jsonedit::parse(&read("plugin/.mcp.json")).is_ok());
        let hooks = read("plugin/hooks/hooks.json");
        let parsed = crate::jsonedit::parse(&hooks).unwrap();
        for event in HOOK_EVENTS {
            assert!(parsed.member("hooks").and_then(|h| h.member(event)).is_some(), "{event}: {hooks}");
        }
        assert!(hooks.contains("sh \\\"${CLAUDE_PLUGIN_ROOT}/hooks/imux-claude-hook.sh\\\" resume") && !hooks.contains('~'), "{hooks}");
        let claude = dir.join("home/.claude");
        let settings = std::fs::read_to_string(claude.join("settings.json")).unwrap();
        assert_eq!(settings, "{\n  \"permissions\": {\n    \"allow\": [\n      \"mcp__plugin_imux_imux__close\"\n    ]\n  }\n}\n");
        assert_eq!(std::fs::read_dir(&claude).unwrap().count(), 1, "there was nothing to keep a copy of");
        assert!(report.contains("claude permissions: allowed mcp__plugin_imux_imux__close"), "{report}");
        // the second run changes nothing and says so
        let again = run(&hooks_in(&dir)).unwrap();
        assert!(again.contains("claude plugin: already installed") && !again.contains("claude permissions:"), "{again}");
        assert_eq!(std::fs::read_to_string(claude.join("settings.json")).unwrap(), settings);
        // without the hooks, the plugin has none
        let bare = scratch("claude-bare");
        let mut plan = hooks_in(&bare);
        plan.claude.as_mut().unwrap().hooks = false;
        run(&plan).unwrap();
        assert!(bare.join("share/claude-plugin/plugin/.mcp.json").exists() && !bare.join("share/claude-plugin/plugin/hooks").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&bare);
    }

    #[test]
    fn old_hooks_leave_the_settings_once_the_plugin_is_registered_and_not_before() {
        let dir = scratch("claude-existing");
        let claude = dir.join("home/.claude");
        std::fs::create_dir_all(&claude).unwrap();
        let mine = settings_of_before(&claude);
        let settings = claude.join("settings.json");
        let script = claude.join(CLAUDE_HOOK_NAME);
        std::fs::write(&settings, &mine).unwrap();
        std::fs::write(&script, CLAUDE_HOOK).unwrap();
        // Claude Code refuses, or is not there: the old hooks keep working, and the commands are said
        for (program, why) in [("false", "ended with"), ("/nonexistent/claude", "was not found")] {
            let report = run(&with_program(&dir, program)).unwrap();
            assert!(report.contains("not registered") && report.contains(why) && report.contains("claude plugin install imux@imux"), "{report}");
            assert_eq!(std::fs::read_to_string(&settings).unwrap(), mine);
            assert!(script.exists());
        }
        let report = run(&hooks_in(&dir)).unwrap();
        assert!(report.contains("took 3 hooks of imux's own out of") && report.contains("which nothing calls now"), "{report}");
        let now = std::fs::read_to_string(&settings).unwrap();
        assert_eq!(now, "{\n  \"permissions\": { \"allow\": [\"Bash(ls)\", \"mcp__plugin_imux_imux__close\"] }\n}\n");
        assert_eq!(std::fs::read_to_string(claude.join("settings.json.imux-backup")).unwrap(), mine, "the file as it was is kept");
        assert!(!script.exists());
        let again = run(&hooks_in(&dir)).unwrap();
        assert!(!again.contains("claude hooks:"), "{again}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), now, "a second run changes nothing");
        // a script of the person's own under that name is not removed
        std::fs::write(&script, "#!/bin/sh\necho mine\n").unwrap();
        run(&hooks_in(&dir)).unwrap();
        assert!(script.exists());
        // a file that cannot be changed safely is left alone, and so is the script it calls
        std::fs::write(&script, CLAUDE_HOOK).unwrap();
        let odd = format!("{{ // mine\n  \"x\": \"sh {} session\"\n}}", script.display());
        std::fs::write(&settings, &odd).unwrap();
        let report = run(&hooks_in(&dir)).unwrap();
        assert!(report.contains("could not be changed safely") && report.contains("take imux's out of it yourself"), "{report}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), odd);
        assert!(script.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_mode_of_a_settings_file_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("claude-mode");
        let claude = dir.join("home/.claude");
        std::fs::create_dir_all(&claude).unwrap();
        std::fs::write(claude.join("settings.json"), "{}").unwrap();
        std::fs::set_permissions(claude.join("settings.json"), std::fs::Permissions::from_mode(0o600)).unwrap();
        run(&hooks_in(&dir)).unwrap();
        assert_eq!(std::fs::metadata(claude.join("settings.json")).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_close_rule_is_not_added_over_the_persons_own_word_or_by_a_plugin_that_is_not_registered() {
        let dir = scratch("claude-rule");
        let claude = dir.join("home/.claude");
        std::fs::create_dir_all(&claude).unwrap();
        let settings = claude.join("settings.json");
        let read = || std::fs::read_to_string(&settings).unwrap();
        for list in ["deny", "ask"] {
            let mine = format!("{{\"permissions\":{{\"{list}\":[\"{CLOSE_RULE}\"]}}}}");
            std::fs::write(&settings, &mine).unwrap();
            let report = run(&hooks_in(&dir)).unwrap();
            assert!(report.contains(&format!("under permissions.{list}; left as it is")), "{report}");
            assert_eq!(read(), mine);
        }
        std::fs::write(&settings, "{}").unwrap();
        run(&with_program(&dir, "false")).unwrap();
        assert_eq!(read(), "{}", "not registered: there is no tool to allow");
        // without the hooks the tools are there all the same
        let mut plan = hooks_in(&dir);
        plan.claude.as_mut().unwrap().hooks = false;
        run(&plan).unwrap();
        assert!(read().contains(CLOSE_RULE), "{}", read());
        // a file that cannot be changed safely: the rule to add is said
        std::fs::write(&settings, "{ // mine\n}").unwrap();
        let report = run(&hooks_in(&dir)).unwrap();
        assert!(report.contains("claude permissions: left") && report.contains("permissions.allow yourself"), "{report}");
        assert_eq!(read(), "{ // mine\n}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_symlinked_script_plugin_file_or_settings_file_is_left_alone() {
        let dir = scratch("claude-links");
        let claude = dir.join("home/.claude");
        std::fs::create_dir_all(&claude).unwrap();
        let theirs = dir.join("dotfiles-settings.json");
        let mine = settings_of_before(&claude);
        std::fs::write(&theirs, &mine).unwrap();
        std::os::unix::fs::symlink(&theirs, claude.join("settings.json")).unwrap();
        let other = dir.join("dotfiles-hook.sh");
        std::fs::write(&other, CLAUDE_HOOK).unwrap();
        std::os::unix::fs::symlink(&other, claude.join(CLAUDE_HOOK_NAME)).unwrap();
        let report = run(&hooks_in(&dir)).unwrap();
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), mine);
        assert!(report.contains("it is a symlink"), "{report}");
        assert!(std::fs::symlink_metadata(claude.join(CLAUDE_HOOK_NAME)).is_ok(), "a linked script stays");
        // a file of the plugin that is a symlink: nothing is registered with half a plugin
        let manifest = dir.join("share/claude-plugin/plugin/.claude-plugin/plugin.json");
        std::fs::remove_file(&manifest).unwrap();
        std::os::unix::fs::symlink(&other, &manifest).unwrap();
        let report = run(&hooks_in(&dir)).unwrap();
        assert_eq!(std::fs::read_to_string(&other).unwrap(), CLAUDE_HOOK);
        assert!(report.contains("left") && report.contains("alone") && !report.contains("installed and on"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_hooks_of_before_are_known_also_by_a_path_with_a_space_and_other_commands_are_not() {
        let script = Path::new("/opt/my claude/imux-claude-hook.sh");
        assert!(is_imux_hook("sh \"/opt/my claude/imux-claude-hook.sh\" session", script));
        assert!(is_imux_hook("sh \"/opt/my claude/imux-claude-hook.sh\" resume", script));
        assert!(is_imux_hook("sh ~/.claude/imux-claude-hook.sh session", script), "as 0.2.0 to 0.3.1 wrote it");
        assert!(is_imux_hook("imux agent name \"$IMUX_PANE_ID\" x", script));
        assert!(is_imux_hook("sh /x/imux-agent-name.sh", script));
        for theirs in ["bash \"/opt/my claude/imux-claude-hook.sh\" session", "sh /srv/x/imux-claude-hook.sh session", "sh \"/opt/my claude/imux-claude-hook.sh\" session; echo more", "echo imux is nice"] {
            assert!(!is_imux_hook(theirs, script), "{theirs}");
        }
        assert_eq!(default_plugin_source(None, Some("/h")), Some(PathBuf::from("/h/.local/share/imux/claude-plugin")));
        assert_eq!(default_plugin_source(Some("/x"), Some("/h")), Some(PathBuf::from("/x/imux/claude-plugin")));
        assert_eq!(default_plugin_source(None, None), None);
    }

    type EnvFn = Box<dyn Fn(&str) -> Option<String>>;

    fn env_for(home: &str, shell: &str) -> EnvFn {
        let (home, shell) = (home.to_string(), shell.to_string());
        Box::new(move |k| match k {
            "HOME" => Some(home.clone()),
            "SHELL" => Some(shell.clone()),
            _ => None,
        })
    }

    fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn setup_is_unfinished_when_the_shell_has_no_line_and_nothing_says_otherwise() {
        let dir = scratch("unfinished");
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let h = home.to_str().unwrap().to_string();
        let state = dir.join("state");
        let env = |shell: &str| env_for(&h, shell);
        // no startup file yet: the one setup would create is named
        assert_eq!(unfinished(&env("/bin/zsh"), Some(&state)), Some(home.join(".zshrc")));
        assert_eq!(unfinished(&env("/usr/bin/fish"), Some(&state)), Some(home.join(".config/fish/config.fish")));
        // a file that has other things but no line
        std::fs::write(home.join(".bashrc"), "export A=1\n").unwrap();
        assert_eq!(unfinished(&env("/bin/bash"), Some(&state)), Some(home.join(".bashrc")));
        // the line is there (however it was put there)
        std::fs::write(home.join(".bashrc"), "eval \"$(imux init bash)\"\n").unwrap();
        assert_eq!(unfinished(&env("/bin/bash"), Some(&state)), None);
        // a shell imux init has no line for, and no shell at all
        assert_eq!(unfinished(&env("/bin/sh"), Some(&state)), None);
        assert_eq!(unfinished(&env("/usr/bin/nu"), Some(&state)), None);
        assert_eq!(unfinished(&env_of(&[("HOME", h_str(&home))]), Some(&state)), None, "no SHELL");
        assert_eq!(unfinished(&env_of(&[("SHELL", "/bin/zsh")]), Some(&state)), None, "no HOME");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn h_str(p: &Path) -> &str {
        // the tests' scratch paths are plain UTF-8
        Box::leak(p.to_str().unwrap().to_string().into_boxed_str())
    }

    #[test]
    fn the_reminder_is_off_after_setup_ran_with_the_variable_and_for_a_file_setup_would_not_touch() {
        let dir = scratch("quiet");
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let state = dir.join("state");
        let h = home.to_str().unwrap().to_string();
        let base = |extra: Option<(&'static str, &'static str)>| {
            let h = h.clone();
            move |k: &str| match (k, extra) {
                ("HOME", _) => Some(h.clone()),
                ("SHELL", _) => Some("/bin/zsh".to_string()),
                (name, Some((n, v))) if name == n => Some(v.to_string()),
                _ => None,
            }
        };
        assert!(unfinished(&base(None), Some(&state)).is_some());
        for off in ["1", "yes", "true"] {
            assert_eq!(unfinished(&base(Some(("IMUX_NO_SETUP_HINT", off))), Some(&state)), None, "{off}");
        }
        for on in ["", "0"] {
            assert!(unfinished(&base(Some(("IMUX_NO_SETUP_HINT", on))), Some(&state)).is_some(), "{on:?} does not turn it off");
        }
        mark_done(&state);
        assert!(state.join(DONE_MARKER).exists());
        assert_eq!(unfinished(&base(None), Some(&state)), None, "setup has run");
        std::fs::remove_file(state.join(DONE_MARKER)).unwrap();
        // a symlinked startup file and a directory in its place are left alone by setup, so no reminder
        std::fs::write(home.join("dot-zshrc"), "# mine\n").unwrap();
        std::os::unix::fs::symlink(home.join("dot-zshrc"), home.join(".zshrc")).unwrap();
        assert_eq!(unfinished(&base(None), Some(&state)), None);
        std::fs::remove_file(home.join(".zshrc")).unwrap();
        std::fs::create_dir(home.join(".zshrc")).unwrap();
        assert_eq!(unfinished(&base(None), Some(&state)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_reminder_is_kept_by_version_and_paths_are_shown_under_home() {
        let dir = scratch("seen");
        let state = dir.join("state");
        assert!(!seen_by_this_version(&state), "nothing yet");
        mark_seen(&state);
        assert!(seen_by_this_version(&state));
        std::fs::write(state.join(SEEN_MARKER), "0.0.1\n").unwrap();
        assert!(!seen_by_this_version(&state), "an older version's mark does not count");
        assert_eq!(shown_path(Path::new("/home/me/.zshrc"), Some("/home/me")), "~/.zshrc");
        assert_eq!(shown_path(Path::new("/etc/zshrc"), Some("/home/me")), "/etc/zshrc");
        assert_eq!(shown_path(Path::new("/home/me/.zshrc"), None), "/home/me/.zshrc");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_says_which_of_the_three_it_is() {
        let dir = scratch("doctor");
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let state = dir.join("state");
        let h = home.to_str().unwrap().to_string();
        let env = |shell: &str| env_for(&h, shell);
        let (key, text) = doctor_line(&env("/bin/zsh"), Some(&state));
        assert_eq!(key, "setup");
        assert!(text.starts_with("not finished: ~/.zshrc has no imux init line"), "{text}");
        std::fs::write(home.join(".zshrc"), "eval \"$(imux init zsh)\"\n").unwrap();
        assert_eq!(doctor_line(&env("/bin/zsh"), Some(&state)).1, "the shell line is in ~/.zshrc");
        assert!(doctor_line(&env("/bin/sh"), Some(&state)).1.contains("no line for your shell"));
        mark_done(&state);
        assert_eq!(doctor_line(&env("/bin/zsh"), Some(&state)).1, "imux setup has been run");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_dir_is_claude_config_dir_when_set_else_home_dot_claude() {
        use std::ffi::OsStr;
        let home = Some(OsStr::new("/home/me"));
        let cwd = Some(Path::new("/work"));
        assert_eq!(claude_dir_from(None, home, cwd), Some(PathBuf::from("/home/me/.claude")), "not set: ~/.claude");
        assert_eq!(claude_dir_from(Some(OsStr::new("/srv/claude")), home, cwd), Some(PathBuf::from("/srv/claude")), "set: that directory");
        assert_eq!(claude_dir_from(Some(OsStr::new("")), home, cwd), Some(PathBuf::from("/home/me/.claude")), "empty counts as not set");
        assert_eq!(claude_dir_from(Some(OsStr::new("cfg/claude")), home, cwd), Some(PathBuf::from("/work/cfg/claude")), "relative: from the current directory, so settings.json holds a whole path");
        assert_eq!(claude_dir_from(Some(OsStr::new("/srv/claude")), None, cwd), Some(PathBuf::from("/srv/claude")), "no home needed when it is set");
        assert_eq!(claude_dir_from(None, None, cwd), None);
        assert_eq!(claude_dir_from(None, Some(OsStr::new("")), cwd), None);
    }

    #[test]
    fn the_hooks_in_a_claude_config_dir_are_taken_out_there_and_only_there() {
        let dir = scratch("cfgdir");
        // outside the home directory, with a space in the name: 0.3.2 quoted the path
        let outside = dir.join("elsewhere/claude config");
        let usual = dir.join("home/.claude");
        for claude in [&outside, &usual] {
            std::fs::create_dir_all(claude).unwrap();
        }
        let script = outside.join(CLAUDE_HOOK_NAME);
        let old = format!("{{\"hooks\":{{\"UserPromptSubmit\":[{{\"hooks\":[{{\"type\":\"command\",\"command\":\"sh \\\"{}\\\" session\"}}]}}]}}}}", script.display());
        std::fs::write(outside.join("settings.json"), &old).unwrap();
        let theirs = settings_of_before(&usual);
        std::fs::write(usual.join("settings.json"), &theirs).unwrap();
        let mut plan = hooks_in(&dir);
        let plugin = plan.claude.as_mut().unwrap();
        (plugin.claude_dir, plugin.config_dir) = (outside.clone(), Some(outside.clone()));
        let report = run(&plan).unwrap();
        assert!(report.contains("took 1 hook of imux's own out of"), "{report}");
        assert_eq!(std::fs::read_to_string(outside.join("settings.json")).unwrap(), "{\n  \"permissions\": {\n    \"allow\": [\n      \"mcp__plugin_imux_imux__close\"\n    ]\n  }\n}");
        assert_eq!(std::fs::read_to_string(usual.join("settings.json")).unwrap(), theirs, "~/.claude is not touched");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
