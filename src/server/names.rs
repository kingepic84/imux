//! Names of agents (P10.6): `imux agent name PANE NAME`, `-t agent:NAME` for every target, and
//! the name kept through a restore.
//!
//! The name lives in the pane's agent record (`AgentRecord::name`), so it goes with the record:
//! released, ended, cleared, or taken over by another program. It is unique among the panes that
//! have a record. A name that matches nothing is `not_found`; it is never read as a pane, window
//! or session name. Names come from the pane or the user, so they are cut to a plain charset
//! (`agent::valid_name`) and are data everywhere they are shown.
//!
//! A restored pane has no record until its program reports again, so the name waits in
//! `Server.pending_names` and is given to the first record the pane gets, if nobody holds it then.
//!
//! The session name (`AgentRecord::session`) is the program's own. Claude Code puts it in the
//! terminal title, so imux takes it from there, from a title that the program in front of the pane
//! set while it is the one reporting as Claude Code; a shell's title is never taken for it. A title
//! often comes before the first report, and waits for it. It is data like any title.

use std::os::fd::AsFd;

use super::Server;
use super::remote::Place;
use crate::errcode::tag;
use crate::log;
use crate::session::layout::PaneId;
use crate::session::{Pane, agent, chrome};

/// The most characters of a title kept while it waits for a report.
const MAX_WAITING_TITLE: usize = 512;

/// What is known about a pane's session name beyond its record.
#[derive(Debug, Default)]
pub struct SessionName {
    /// The name and the one before it that a restored pane had, until it gets a record.
    pub saved: Option<(Option<String>, Option<String>)>,
    /// A title waiting for a report, and the process that was in front when it was set.
    title: Option<(i32, String)>,
    /// The process that was in front when the pane last reported: its titles name the session.
    owner: Option<i32>,
}

/// The process in front of a pane.
fn front(pane: &Pane) -> i32 {
    crate::tty::proc::foreground_pid(pane.pty.master.as_fd()).unwrap_or(pane.pty.child.as_raw())
}

impl Server {
    /// The pane whose agent has this name.
    pub(super) fn pane_named(&self, name: &str) -> Option<PaneId> {
        self.sessions
            .iter()
            .flat_map(|s| s.windows.iter())
            .flat_map(|w| w.panes.iter())
            .find(|(_, p)| p.agent.as_ref().and_then(|a| a.name.as_deref()) == Some(name))
            .map(|(id, _)| *id)
    }

    /// `agent:NAME` as a place.
    pub(super) fn place_of_agent(&self, name: &str) -> Result<Place, String> {
        agent::valid_name(name)
            .then(|| self.pane_named(name))
            .flatten()
            .and_then(|id| self.place_of_pane(id))
            .ok_or_else(|| tag("not_found", &format!("can't find agent: {name}")))
    }

    /// `api-agent-resolve WORD`: the pane of an agent named WORD, or of the pane number WORD. What
    /// `imux agent ...` uses to take a name where it takes a pane.
    pub(super) fn cmd_agent_resolve(&self, rest: &[String]) -> Result<String, String> {
        let [word] = rest else { return Err(tag("invalid_argument", "usage: api-agent-resolve name")) };
        if let Some(id) = word.trim_start_matches('%').parse::<PaneId>().ok().filter(|_| word.trim_start_matches('%').bytes().all(|b| b.is_ascii_digit())) {
            return self.place_of_pane(id).map(|_| format!("{id}\n")).ok_or_else(|| tag("not_found", &format!("no pane {id}")));
        }
        let name = word.strip_prefix("agent:").unwrap_or(word);
        self.place_of_agent(name).map(|p| format!("{}\n", p.pane))
    }

    /// `api-agent-name PANE NAME` (an empty NAME takes the name off).
    pub(super) fn cmd_agent_name(&mut self, rest: &[String]) -> Result<String, String> {
        let [pane, name] = rest else { return Err(tag("invalid_argument", "usage: api-agent-name pane name")) };
        let id = pane.trim_start_matches('%').parse::<PaneId>().map_err(|_| tag("invalid_argument", &format!("{pane:?} is not a pane number")))?;
        if !name.is_empty() && !agent::valid_name(name) {
            return Err(tag("invalid_argument", &format!("a name is a lowercase letter, then lowercase letters, digits, _ and -, at most {} characters", agent::MAX_NAME)));
        }
        let place = self.place_of_pane(id).ok_or_else(|| tag("not_found", &format!("no pane {id}")))?;
        let held = (!name.is_empty()).then(|| self.pane_named(name)).flatten();
        if let Some(other) = held.filter(|other| *other != id) {
            return Err(tag("invalid_argument", &format!("the name {name} is already the name of the agent in pane {other}")));
        }
        let pane = self.sessions[place.si].windows[place.wi].panes.get_mut(&id).ok_or_else(|| tag("not_found", &format!("no pane {id}")))?;
        let record = pane.agent.as_mut().ok_or_else(|| tag("agent_not_running", &format!("pane {id} has no agent record to name")))?;
        record.name = (!name.is_empty()).then(|| name.clone());
        self.pending_names.remove(&id);
        self.started_names.remove(&id);
        self.dirty = true;
        log::info(&format!("agent name: pane {id} is {}", if name.is_empty() { "unnamed" } else { name }));
        Ok("ok\n".to_string())
    }

    /// `api-agent-session PANE TEXT` (an empty TEXT takes the name off): the name of the program's
    /// own session, given by its hook. It is data (cleaned, cut), shown by `agent get` and in the
    /// agent panel; the name already there again changes nothing, so the hook may say it on every
    /// prompt and the name before it is kept apart.
    pub(super) fn cmd_agent_session(&mut self, rest: &[String]) -> Result<String, String> {
        let [pane, text] = rest else { return Err(tag("invalid_argument", "usage: api-agent-session pane name")) };
        let id = pane.trim_start_matches('%').parse::<PaneId>().map_err(|_| tag("invalid_argument", &format!("{pane:?} is not a pane number")))?;
        let place = self.place_of_pane(id).ok_or_else(|| tag("not_found", &format!("no pane {id}")))?;
        let pane = self.sessions[place.si].windows[place.wi].panes.get_mut(&id).ok_or_else(|| tag("not_found", &format!("no pane {id}")))?;
        let record = pane.agent.as_mut().ok_or_else(|| tag("agent_not_running", &format!("pane {id} has no agent record to give a session name")))?;
        let changed = agent::set_session(record, text);
        record.session_said = record.session.is_some();
        let now = record.session.clone();
        if changed {
            self.dirty = true;
            log::info(&format!("agent session: pane {id} is called {:?}", now.as_deref().unwrap_or("")));
        }
        Ok("ok\n".to_string())
    }

    /// Give a pane that has just got its first record the name it had before a restore.
    pub(super) fn adopt_pending_name(&mut self, id: PaneId) {
        let Some(name) = self.pending_names.get(&id).cloned() else { return };
        let Some(place) = self.place_of_pane(id) else { return };
        let has_record = self.sessions[place.si].windows[place.wi].panes.get(&id).is_some_and(|p| p.agent.is_some());
        if !has_record {
            return;
        }
        // A name from `agent start` stays waiting while its program runs: the program may clear or
        // replace its record on the way up, and the name must go to the next one.
        let sticky = self.started_names.contains(&id);
        if !sticky {
            self.pending_names.remove(&id);
        }
        match self.pane_named(&name) {
            Some(holder) if holder == id => return,
            Some(_) => {
                self.forget_start_name(id);
                log::info(&format!("agent name {name} of pane {id} is taken, not restored"));
                return;
            }
            None => {}
        }
        if let Some(record) = self.sessions[place.si].windows[place.wi].panes.get_mut(&id).and_then(|p| p.agent.as_mut()) {
            record.name = Some(name);
            self.dirty = true;
        }
    }

    /// A pane's program set its terminal title. When it names a Claude Code session, it is the
    /// session name of the record if the program that reports is the one that set it, else it waits
    /// for that program's report. A later title takes the waiting one's place, also one that names
    /// nothing (Claude Code's own name, shown while a session has none): what was there before it
    /// is no longer the title.
    pub(super) fn pane_title(&mut self, id: PaneId, title: &str) {
        let name = chrome::session_title(title);
        let Some(place) = self.place_of_pane(id) else { return };
        let Some(pane) = self.sessions[place.si].windows[place.wi].panes.get_mut(&id) else { return };
        let now = front(pane);
        let known = self.session_names.entry(id).or_default();
        match pane.agent.as_mut() {
            Some(record) if chrome::is_claude(record.app.as_deref()) && known.owner == Some(now) => {
                if let Some(name) = name
                    && agent::title_session(record, name)
                {
                    self.dirty = true;
                    log::info(&format!("agent session: pane {id} is called {:?}", record.session.as_deref().unwrap_or("")));
                }
            }
            _ => known.title = name.map(|n| (now, n.chars().take(MAX_WAITING_TITLE).collect())),
        }
    }

    /// A pane has just reported: give its record the session names the pane had before a restore,
    /// and the one in the title that the reporting program set before it reported.
    pub(super) fn adopt_session(&mut self, id: PaneId) {
        let Some(place) = self.place_of_pane(id) else { return };
        let Some(pane) = self.sessions[place.si].windows[place.wi].panes.get_mut(&id) else { return };
        let now = front(pane);
        let Some(record) = pane.agent.as_mut() else { return };
        let known = self.session_names.entry(id).or_default();
        if let Some((name, before)) = known.saved.take()
            && record.session.is_none()
        {
            agent::restore_session(record, name.as_deref(), before.as_deref());
            self.dirty = true;
        }
        if chrome::is_claude(record.app.as_deref()) {
            known.owner = Some(now);
            if let Some((_, name)) = known.title.take_if(|(by, _)| *by == now)
                && agent::title_session(record, &name)
            {
                self.dirty = true;
            }
        }
    }

    /// The program that `agent start` typed into a pane is over (or its name was changed by hand):
    /// stop giving the waiting name to the pane's records.
    pub(super) fn forget_start_name(&mut self, id: PaneId) {
        if self.started_names.remove(&id) {
            self.pending_names.remove(&id);
        }
    }

    /// Forget the waiting names of panes that are gone.
    pub(super) fn prune_pending_names(&mut self) {
        let gone: Vec<PaneId> = self.pending_names.keys().chain(self.session_names.keys()).copied().filter(|id| self.place_of_pane(*id).is_none()).collect();
        for id in gone {
            self.pending_names.remove(&id);
            self.started_names.remove(&id);
            self.session_names.remove(&id);
        }
    }
}
