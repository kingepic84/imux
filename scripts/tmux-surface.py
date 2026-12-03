#!/usr/bin/env python3
"""Run every command and flag of the installed tmux (`tmux list-commands`) against a scratch imux
server, the way the `tmux` link does, and print what it does not take.

    python3 scripts/tmux-surface.py target/debug/imux [corpus-dir]

With a directory of checked-out tools (tmux plugins, session managers, file managers) it also
counts how many of them mention each command or flag, so the gaps that real tools meet come first.
Nothing in that directory is run, only read. A line marked `maybe` is often an artifact of the
dummy arguments (`bind-key` with a command that does not exist, a layout that is not one): look at
it by hand before calling it a gap.
"""
import collections, os, re, shutil, subprocess, sys, tempfile

imux = sys.argv[1]
corpus = sys.argv[2] if len(sys.argv) > 2 else None

usage = subprocess.run(["tmux", "list-commands"], capture_output=True, text=True).stdout.splitlines()
cmds = {}
for line in usage:
    m = re.match(r"^(\S+)(?: \((\S+)\))? (.*)$", line)
    if not m:
        continue
    name, alias, rest = m.groups()
    flags = {}
    for g in re.findall(r"\[(-[^\]]*)\]", rest):
        parts = g.split()
        if len(parts) == 1:
            for ch in parts[0][1:]:
                flags[ch] = None
        else:
            flags[parts[0][1]] = parts[1]
    positional = [w for w in re.sub(r"\[[^\]]*\]", " ", rest).split() if not w.startswith("-")]
    cmds[name] = {"alias": alias, "flags": flags, "pos": positional}

work = tempfile.mkdtemp(prefix="tmux-surface")
env = {"PATH": "/usr/bin:/bin", "HOME": work, "TMPDIR": work, "IMUX_STATE_DIR": work + "/state", "IMUX_NO_SETUP_HINT": "1",
       "IMUX_CONFIG": "/dev/null", "TERM": "xterm-256color", "SHELL": "/bin/sh", "HISTFILE": "/dev/null"}


def run(args):
    try:
        p = subprocess.run([imux, "-L", "tmux-surface"] + args, capture_output=True, text=True, timeout=4, env=env, stdin=subprocess.DEVNULL)
        return p.returncode, p.stdout + p.stderr
    except subprocess.TimeoutExpired:
        return 124, "timeout"


def fresh():
    run(["kill-server"])
    run(["new-session", "-d", "-s", "t", "-x", "100", "-y", "30"])
    run(["new-window", "-d", "-t", "t:"])
    run(["split-window", "-d", "-t", "t:0"])


def dummy(argname):
    a = (argname or "x").lower()
    if any(k in a for k in ("width", "height", "size", "lines", "number", "delay", "repeat", "index", "count", "percentage")):
        return "10"
    return "t:" if "target" in a else "x"


# these wait, need a terminal, or run what they are given
skip = {"kill-server", "start-server", "wait-for", "suspend-client", "lock-server", "lock-session", "lock-client", "attach-session", "run-shell",
        "if-shell", "confirm-before", "command-prompt", "display-menu", "display-popup", "pipe-pane", "choose-buffer", "choose-client",
        "choose-tree", "customize-mode"}
FLAGERR = re.compile(r"unexpected argument -|unknown flag|invalid flag|unsupported flag|unknown option -|bad flag|unrecognized option|usage:", re.I)
CMDERR = re.compile(r"unknown command|no such command|ambiguous command", re.I)
found = []
fresh()
for name, d in sorted(cmds.items()):
    if name in skip:
        continue
    pos = [dummy(a) for a in d["pos"]]
    for f, fl in [("", [])] + [(f, [f"-{f}"] + ([dummy(v)] if v else [])) for f, v in sorted(d["flags"].items())]:
        rc, out = run([name] + fl + pos)
        if rc == 124:
            kind = "timeout"
        elif CMDERR.search(out):
            kind = "unknown command"
        elif FLAGERR.search(out):
            kind = "flag" if f else "usage"
        else:
            continue
        found.append((name, f, kind, re.sub(r'\{"time".*', "", out).strip().replace("\n", " ")[:80]))
        if run(["has-session", "-t", "t"])[0] != 0:
            fresh()
run(["kill-server"])
shutil.rmtree(work, ignore_errors=True)

used = collections.defaultdict(set)
if corpus:
    tok = re.compile(r'"[^"]*"|\'[^\']*\'|[^\s,()\[\]{}=;|&`]+')
    names = {n: n for n in cmds}
    names.update({d["alias"]: n for n, d in cmds.items() if d["alias"]})
    for root, dirs, files in os.walk(corpus):
        dirs[:] = [d for d in dirs if d not in (".git", "node_modules", "target", "vendor")]
        repo = os.path.relpath(root, corpus).split(os.sep)[0]
        for f in files:
            p = os.path.join(root, f)
            try:
                if os.path.getsize(p) > 400_000:
                    continue
                text = open(p, encoding="utf8", errors="replace").read()
            except OSError:
                continue
            for ln in text.splitlines():
                if "tmux" not in ln and "cmd(" not in ln:
                    continue
                ts = [t.strip("\"'") for t in tok.findall(ln)]
                for i, t in enumerate(ts):
                    if t in names:
                        c = names[t]
                        used[(c, "")].add(repo)
                        for w in ts[i + 1:i + 12]:
                            if w in names and w != t:
                                break
                            if re.fullmatch(r"-[A-Za-z]+", w):
                                for ch in w[1:]:
                                    if ch in cmds[c]["flags"]:
                                        used[(c, ch)].add(repo)
                        break

rows = sorted(found, key=lambda r: (-len(used.get((r[0], r[1]), ())), r[0], r[1]))
print(f"{len(cmds)} tmux commands; {len(found)} lines imux did not take (a flag of a command is `maybe` a gap, see the top of this file)")
for name, f, kind, msg in rows:
    n = len(used.get((name, f), ()))
    seen = f"{n:>2} tools  " if corpus else ""
    print(f"{seen}{name}{' -' + f if f else '':<4} {kind:<16} {msg}")
