//! The repository wizard looks `repos-depth` levels below `repos-dir` (-1 by default, as deep as
//! it goes; 1 is the directories in it, 8 is the most), lists a repository by its path below
//! `repos-dir`, does not search inside a repository, and does not enter hidden directories or
//! `node_modules`.
use crate::support::*;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(15);

#[test]
fn q_reposdepth() {
    let mut e = Env::new("qrd");
    let repos = e.path("repos");
    let conf = e.write("conf", &format!("set autosave-interval 0\nset repos-dir \"{}\"\n", repos.display()));
    e.set("IMUX_CONFIG", &p(&conf));
    let mut t = Check::new("q_reposdepth");
    for d in ["top/.git", "work/api/.git", "work/old/lib/.git", "top/vendor/dep/.git", "node_modules/pkg/.git", ".hidden/x/.git"] {
        std::fs::create_dir_all(repos.join(d)).unwrap();
    }
    let mut c = e.client(100, 30, &["new", "-s", "w"]);
    assert!(e.has_client(), "the client did not attach");
    assert!(c.wait_drawn(LONG), "the client drew nothing");

    t.section("as deep as it goes by default");
    t.ok("repos-depth is -1 by default", e.out(&["show-options", "-gv", "repos-depth"]).trim() == "-1");
    c.send(b"\x02W");
    t.ok("a repository below another directory is listed by its path", c.wait_seen("work/old/lib", LONG));
    t.ok("and the first level", c.seen("top") && c.seen("work/api"));
    t.ok("not one inside a repository", !c.seen("vendor"));
    t.ok("not node_modules", !c.seen("pkg"));
    t.ok("not a hidden directory", !c.text().contains(".hidden"));
    c.send(b"q");
    assert!(c.wait_gone("work/old/lib", LONG), "the picker did not close");

    t.section("one level");
    t.ok("the option takes 1", e.run(&["set", "-g", "repos-depth", "1"]).code == 0);
    c.clear();
    c.send(b"\x02W");
    t.ok("the picker lists a repository", c.wait_seen("top", LONG));
    t.ok("not one below another directory", !c.text().contains("api"));
    c.send(b"q");
    assert!(c.wait_gone("top", LONG), "the picker did not close");

    t.section("two levels, and the limits of the option");
    t.ok("the option takes 2", e.run(&["set", "-g", "repos-depth", "2"]).code == 0);
    c.clear();
    c.send(b"\x02W");
    t.ok("a repository one directory down is listed", c.wait_seen("work/api", LONG));
    t.ok("not one three levels down", !c.text().contains("lib"));
    c.send(b"q");
    assert!(c.wait_gone("work/api", LONG), "the picker did not close");
    t.ok("-1 is taken again", e.run(&["set", "-g", "repos-depth", "-1"]).code == 0 && e.out(&["show-options", "-gv", "repos-depth"]).trim() == "-1");
    t.ok("8 is the most", e.run(&["set", "-g", "repos-depth", "8"]).code == 0);
    t.ok("0 is not a depth", e.run(&["set", "-g", "repos-depth", "0"]).code != 0);
    t.ok("nor 9", e.run(&["set", "-g", "repos-depth", "9"]).code != 0);
    c.send(b"\x02d");
    c.wait_exit(Duration::from_secs(3));
    e.kill_server();
    t.finish();
}
