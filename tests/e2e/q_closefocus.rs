//! Closing the active pane goes back to the pane that was active before it, and so on through every
//! close, not only one step and then to the first pane. A pane split off with `-d` was never active.
//! `split-pane` is taken as `split-window`, also in a binding that picks the direction by size.
use crate::support::*;
use std::time::Duration;

#[test]
fn q_closefocus() {
    let mut e = Env::new("qcf");
    let conf = e.write(
        "imux.conf",
        "set -g status off\nbind -n M-Enter if-shell '[ \"$(expr #{pane_width} \\* 10)\" -ge \"$(expr #{pane_height} \\* 20)\" ]' \\\n  'split-pane -h -c \"#{pane_current_path}\"' \\\n  'split-pane -v -c \"#{pane_current_path}\"'\n",
    );
    e.set("IMUX_CONFIG", &p(&conf));
    let mut t = Check::new("q_closefocus");
    let active = |e: &Env| e.var("cf:", "#{pane_id}");
    let run = |e: &Env, args: &[&str]| assert_eq!(e.run(args).code, 0, "{args:?}");
    let window = |e: &Env| {
        e.run(&["kill-session", "-t", "cf"]);
        e.session("cf", "w");
        active(e)
    };
    e.session("keep", "w");

    t.section("close after close");
    let first = window(&e);
    let mut made = vec![first];
    for _ in 0..4 {
        run(&e, &["split-window", "-h", "-t", made.last().unwrap(), "-l", "20"]);
        made.push(active(&e));
    }
    // look at the second, so the way back is not the order the panes are in
    run(&e, &["select-pane", "-t", &made[1]]);
    run(&e, &["select-pane", "-t", &made[4]]);
    for back in [&made[1], &made[3], &made[2], &made[0]] {
        let closing = active(&e);
        run(&e, &["kill-pane", "-t", &closing]);
        t.ok(&format!("closing {closing} goes back to {back}"), active(&e) == *back);
    }

    t.section("a pane that was never active");
    let first = window(&e);
    run(&e, &["split-window", "-h", "-t", &first]);
    let second = active(&e);
    run(&e, &["split-window", "-d", "-v", "-t", &second]);
    run(&e, &["kill-pane", "-t", &second]);
    t.ok("is passed over for the one that was", active(&e) == first);

    t.section("with none that was active");
    let first = window(&e);
    run(&e, &["split-window", "-d", "-h", "-t", &first]);
    let panes = e.out(&["list-panes", "-t", "cf:", "-F", "#{pane_id}"]);
    let other = panes.lines().find(|id| *id != first).expect("two panes").to_string();
    run(&e, &["select-pane", "-l", "-t", "cf:"]);
    t.ok("of two panes, last-pane goes to the other", active(&e) == other);
    let first = window(&e);
    run(&e, &["split-window", "-d", "-h", "-t", &first]);
    run(&e, &["kill-pane", "-t", &first]);
    t.ok("closing it goes to the pane that is left", e.out(&["list-panes", "-t", "cf:"]).lines().count() == 1);

    t.section("split-pane");
    let first = window(&e);
    t.ok("is a command", e.run(&["split-pane", "-d", "-h", "-t", &first]).code == 0);
    t.ok("and splits the window", e.out(&["list-panes", "-t", "cf:"]).lines().count() == 2);
    e.kill_server();
    let count = |e: &Env, n: usize| wait_until(Duration::from_secs(30), || e.out(&["list-panes", "-t", "work:", "-F", "#{pane_top},#{pane_left}"]).lines().count() == n);
    for (cols, rows, side_by_side) in [(160, 40, true), (60, 50, false)] {
        let mut client = e.client(cols, rows, &["new", "-A", "-s", "work"]);
        assert!(e.has_client(), "the client did not attach");
        assert!(count(&e, 1) && e.ready("work:", Duration::from_millis(600)));
        client.send(b"\x1b\r");
        let split = count(&e, 2);
        let places = e.out(&["list-panes", "-t", "work:", "-F", "#{pane_top},#{pane_left}"]);
        let beside = places.lines().nth(1).is_some_and(|second| second.starts_with("0,"));
        t.ok(&format!("a binding with it splits a {cols}x{rows} pane the way its size says"), split && beside == side_by_side);
        e.kill_server();
    }
    t.finish();
}
