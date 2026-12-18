//! Members: the people of the organisation that lives in this world.
//!
//! A member has a name and a role. One member is seated: the person at this window now, to whom what the
//! window does is credited (the applications they asked for, what they did in them). Roles say what a seat
//! may do: an owner manages members, a builder asks for applications and changes them, a viewer uses them.
//!
//! A world with no members works as it always has, for one person. This is a record of who is who on a
//! machine people share and trust: taking a seat is a choice, not a sign-in, so roles keep people out of
//! each other's way and do not keep anyone out.
use crate::{Reject, Store, sql};
use serde_json::{Value as J, json};
use rusqlite::params;

pub const ROLES: [&str; 3] = ["owner", "builder", "viewer"];

#[derive(Clone, Debug)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub role: String,
    /// Seated at this window now.
    pub here: bool,
    /// The applications this member asked for.
    pub built: Vec<String>,
    /// How many times this member did something in an application (a press, a change).
    pub acts: i64,
}

fn id_of(name: &str) -> String {
    let s: String = name.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let s = s.trim_matches('_').to_string();
    if s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) { s.chars().take(32).collect() } else { format!("m_{}", s.chars().take(30).collect::<String>()) }
}

impl Store {
    pub(crate) fn init_people(&self) -> Result<(), Reject> {
        self.db.execute_batch(
            "create table if not exists member (id text primary key, name text not null, role text not null, at real not null default (unixepoch('subsec')));
             create table if not exists seat (one integer primary key check (one = 0), member text not null);
             create table if not exists shown (name text primary key, value text not null);
             create table if not exists day (member text not null, day integer not null, n integer not null default 0, primary key (member, day));
             create table if not exists own (member text not null, space text not null, id text not null, value text not null, base text not null, primary key (member, space, id));
             create table if not exists seen (member text primary key, at real not null, space text not null default '');
             create table if not exists invite (member text primary key, token text not null unique);
             create table if not exists credit (member text not null, space text not null, kind text not null, n integer not null default 0, at real not null, primary key (member, space, kind));",
        ).map_err(sql)
    }

    /// The seated member: (id, role). None in a world with no members.
    pub fn seat(&self) -> Option<(String, String)> {
        if let Some(m) = &self.acting {
            if let Ok(r) = self.db.query_row("select id, role from member where id = ?1", params![m], |r| Ok((r.get(0)?, r.get(1)?))) {
                return Some(r);
            }
        }
        self.db.query_row("select m.id, m.role from seat s join member m on m.id = s.member", [], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }

    pub fn members(&self) -> Vec<Member> {
        let here = self.seat().map(|s| s.0);
        let Ok(mut q) = self.db.prepare("select id, name, role from member order by at") else { return vec![] };
        let rows: Vec<(String, String, String)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()).unwrap_or_default();
        rows.into_iter().map(|(id, name, role)| {
            let built: Vec<String> = self.db.prepare("select space from credit where member = ?1 and kind = 'built' order by at").and_then(|mut q| q.query_map(params![id], |r| r.get(0)).map(|r| r.flatten().collect())).unwrap_or_default();
            let acts: i64 = self.db.query_row("select coalesce(sum(n), 0) from credit where member = ?1 and kind = 'act'", params![id], |r| r.get(0)).unwrap_or(0);
            Member { here: here.as_deref() == Some(id.as_str()), id, name, role, built, acts }
        }).collect()
    }

    /// What the engine last wrote into a state it feeds, so that a different value there is known to be the
    /// person's doing (a press on a screen) and not the engine's own earlier write.
    pub fn shown(&self, name: &str) -> String {
        self.db.query_row("select value from shown where name = ?1", params![name], |r| r.get(0)).unwrap_or_default()
    }
    pub fn set_shown(&self, name: &str, value: &str) {
        let _ = self.db.execute("insert into shown (name, value) values (?1, ?2) on conflict (name) do update set value = excluded.value where shown.value is not excluded.value", params![name, value]);
    }

    /// Who asked for an application, by name. None when nobody is on record.
    pub fn maker(&self, space: &str) -> Option<String> {
        self.db.query_row("select m.name from credit c join member m on m.id = c.member where c.space = ?1 and c.kind = 'built' order by c.at limit 1", params![space], |r| r.get(0)).ok()
    }

    /// Whether the seated member may do this: "build" (ask for an application or a change), "change" (alter
    /// an application by hand) or "manage" (members and roles). Always yes in a world with no members.
    pub fn may(&self, what: &str) -> Result<(), Reject> {
        let Some((id, role)) = self.seat() else { return Ok(()) };
        let ok = match what {
            "manage" => role == "owner",
            _ => role != "viewer",
        };
        if ok {
            return Ok(());
        }
        let needs = if what == "manage" { "an owner" } else { "a builder or an owner" };
        Err(Reject::new("not_allowed", format!("{id} is seated as a {role}; this takes {needs}")).hint("an owner can change the role on the Company screen, or with `medium member role ID ROLE`"))
    }

    /// Adds a member. The first one is the owner and takes the seat; after that only an owner adds.
    pub fn add_member(&mut self, name: &str, role: Option<&str>) -> Result<Member, Reject> {
        let name: String = name.trim().chars().take(40).collect();
        if name.is_empty() {
            return Err(Reject::new("invalid_value", "a member needs a name"));
        }
        let first = self.members().is_empty();
        if !first {
            self.may("manage")?;
        }
        let role = if first { "owner" } else { role.unwrap_or("builder") };
        if !ROLES.contains(&role) {
            return Err(Reject::new("invalid_value", format!("a role is one of {}", ROLES.join(", "))));
        }
        let mut id = id_of(&name);
        let mut n = 2;
        while self.db.query_row("select 1 from member where id = ?1", params![id], |_| Ok(())).is_ok() {
            id = format!("{}_{n}", id_of(&name));
            n += 1;
        }
        self.db.execute("insert into member (id, name, role) values (?1, ?2, ?3)", params![id, name, role]).map_err(sql)?;
        if first {
            self.db.execute("insert or replace into seat (one, member) values (0, ?1)", params![id]).map_err(sql)?;
        }
        Ok(self.members().into_iter().find(|m| m.id == id).expect("just added"))
    }

    /// Changes a member's role. There is always an owner left.
    pub fn set_role(&mut self, id: &str, role: &str) -> Result<(), Reject> {
        self.may("manage")?;
        if !ROLES.contains(&role) {
            return Err(Reject::new("invalid_value", format!("a role is one of {}", ROLES.join(", "))));
        }
        let members = self.members();
        let Some(m) = members.iter().find(|m| m.id == id) else { return Err(Reject::new("unknown_entity", format!("there is no member {id}"))) };
        if m.role == "owner" && role != "owner" && members.iter().filter(|x| x.role == "owner").count() == 1 {
            return Err(Reject::new("not_allowed", "the organisation would be left without an owner"));
        }
        self.db.execute("update member set role = ?2 where id = ?1", params![id, role]).map_err(sql)?;
        Ok(())
    }

    /// Takes a member out. What they built stays, with their name no longer on it.
    pub fn remove_member(&mut self, id: &str) -> Result<(), Reject> {
        self.may("manage")?;
        let members = self.members();
        let Some(m) = members.iter().find(|m| m.id == id) else { return Err(Reject::new("unknown_entity", format!("there is no member {id}"))) };
        if m.role == "owner" && members.iter().filter(|x| x.role == "owner").count() == 1 {
            return Err(Reject::new("not_allowed", "the organisation would be left without an owner"));
        }
        if m.here {
            return Err(Reject::new("not_allowed", "the seated member cannot be removed; seat someone else first"));
        }
        self.db.execute("delete from member where id = ?1", params![id]).map_err(sql)?;
        self.db.execute("delete from credit where member = ?1", params![id]).map_err(sql)?;
        self.db.execute("delete from day where member = ?1", params![id]).map_err(sql)?;
        self.db.execute("delete from invite where member = ?1", params![id]).map_err(sql)?;
        self.db.execute("delete from own where member = ?1", params![id]).map_err(sql)?;
        self.db.execute("delete from seen where member = ?1", params![id]).map_err(sql)?;
        Ok(())
    }

    /// Seats a member at this window.
    pub fn sit(&mut self, id: &str) -> Result<(), Reject> {
        if self.db.query_row("select 1 from member where id = ?1", params![id], |_| Ok(())).is_err() {
            return Err(Reject::new("unknown_entity", format!("there is no member {id}")).hint("`medium members` lists them"));
        }
        self.db.execute("insert or replace into seat (one, member) values (0, ?1)", params![id]).map_err(sql)?;
        Ok(())
    }

    /// Credits the seated member: `built` once for an application they asked for, `act` each time they do
    /// something in one.
    pub fn credit(&self, space: &str, kind: &str) {
        let Some((id, _)) = self.seat() else { return };
        if matches!(space, "origin" | "company" | "workshop") && kind == "act" {
            return;
        }
        let _ = self.db.execute("insert into credit (member, space, kind, n, at) values (?1, ?2, ?3, 1, unixepoch('subsec')) on conflict (member, space, kind) do update set n = n + ?4, at = case when ?4 = 1 then unixepoch('subsec') else at end", params![id, space, kind, if kind == "act" { 1 } else { 0 }]);
        self.mark(&id, self.today(), if kind == "act" { 1 } else { 0 });
    }

    /// Has this connection act as a member (see `acting`), or as the one seated at the machine again.
    pub fn act_as(&mut self, member: Option<&str>) {
        self.acting = member.map(str::to_string);
        self.own = member.is_some();
    }

    /// Has this connection keep its member's own view (see `commit_own`): the window does, for whoever is
    /// seated at it, as a browser does for whoever its link belongs to.
    pub fn keep_own_view(&mut self, on: bool) {
        self.own = on;
    }

    /// The world as this connection's member has it on screen: the values they chose or typed for
    /// themselves laid over the world's. A value the world has since changed (an agent rebuilt the screen,
    /// a worker wrote its answer) wins over the member's older one.
    pub fn own_view(&self, world: &mut medium_kernel::World) {
        if !self.own {
            return;
        }
        let Some((m, _)) = self.seat() else { return };
        let rows: Vec<(String, String, String, String)> = self.db.prepare("select space, id, value, base from own where member = ?1").and_then(|mut q| q.query_map(params![m], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect())).unwrap_or_default();
        for (space, id, value, base) in rows {
            let Some(n) = world.spaces.get_mut(&space).and_then(|s| s.get_mut(&id)) else { continue };
            if n["value"].to_string() == base {
                if let Ok(v) = serde_json::from_str(&value) {
                    n["value"] = v;
                }
            }
        }
    }

    /// A commit by a member who came in by a link. Several people use one application at once, so what
    /// one of them does is split in two. The organisation's records (lists, and any state that is a
    /// company record, `"shared": "name"`, or fed from outside) change in the world, for everyone, exactly as the action
    /// says. Everything else an action sets (which screen is showing, what is selected, a form half filled
    /// in, a filter) is that member's own view and is kept for them alone, so two people in the same
    /// application do not move each other around.
    ///
    /// The action runs on the world with the member's view laid over it, in one batch: their values go
    /// in, the action runs, and the world's values for those states come back. What the action left in
    /// them is worked out beside it and kept as the member's.
    pub(crate) fn commit_own(&mut self, request: &J) -> Result<crate::Committed, Reject> {
        let Some((member, _)) = self.seat() else { return self.commit_as(request, false) };
        let ops: Vec<J> = request["ops"].as_array().cloned().unwrap_or_default();
        let Some(space) = ops.iter().find_map(|o| o["space"].as_str()).map(str::to_string) else { return self.commit_as(request, false) };
        let (rev, world) = self.read()?;
        // making an application, or removing one, is for everyone: there is no view of it to keep apart
        if !world.spaces.contains_key(&space) {
            return self.commit_as(request, false);
        }
        let mut view = world.clone();
        self.own_view(&mut view);
        let (after, _) = medium_kernel::apply_batch(&view, &ops)?;
        if !after.spaces.contains_key(&space) {
            return self.commit_as(request, false);
        }
        let list = |v: &J| v.as_array().is_some_and(|l| l.first().and_then(J::as_str) == Some("list"));
        // a worker's status and answer are the world's: the runner reads them there
        let (was, seen, now) = (world.space(&space)?, view.space(&space)?, after.space(&space)?);
        let of_worker = |id: &str| id.split_once('.').is_some_and(|(part, _)| was.get(part).is_some_and(|n| n["kind"] == "worker"));
        let own = |n: &J, a: &J, b: &J| n["kind"] == "state" && n.get("shared").is_none() && n.get("source").is_none() && (n["shape"][0] == "row" || !(list(a) || list(b)));
        let patch = |id: &str, v: &J| json!({"op": "patch", "space": space, "id": id, "fields": {"value": v}});
        let (mut put, mut back, mut mine) = (vec![], vec![], vec![]);
        for (id, n) in now {
            let (Some(w), Some(v)) = (was.get(id), seen.get(id)) else { continue };
            let (wv, vv, av) = (&w["value"], &v["value"], &n["value"]);
            if (vv == wv && av == wv) || !own(n, wv, av) || of_worker(id) {
                continue;
            }
            if vv != wv {
                put.push(patch(id, vv));
            }
            back.push(patch(id, wv));
            mine.push((id.clone(), av.clone(), wv.clone()));
        }
        // when all that changed is the member's own (typing in their field, going to another screen, moving a
        // slider of theirs), nothing changes for anyone else and no revision is written
        let only_own = after.spaces.iter().all(|(sp, nodes)| {
            if after.spaces.held(sp).zip(view.spaces.held(sp)).is_some_and(|(a, b)| std::sync::Arc::ptr_eq(a, b)) {
                return true;
            }
            let (Some(a), Some(b)) = (nodes.as_object(), view.spaces.get(sp).and_then(J::as_object)) else { return false };
            a.len() == b.len() && a.iter().all(|(id, n)| b.get(id).is_some_and(|o| o == n || (*sp == space && mine.iter().any(|m| m.0 == *id) && {
                let (mut x, mut y) = (n.clone(), o.clone());
                x["value"] = J::Null;
                y["value"] = J::Null;
                x == y
            })))
        }) && after.library == view.library;
        let done = if only_own {
            crate::Committed { revision: rev, faults: vec![], rebased: 0, proposal: None }
        } else {
            let batch: Vec<J> = put.into_iter().chain(ops).chain(back).collect();
            let mut request = request.clone();
            request["ops"] = J::Array(batch);
            self.commit_as(&request, false)?
        };
        for (id, value, base) in mine {
            if value == base {
                let _ = self.db.execute("delete from own where member = ?1 and space = ?2 and id = ?3", params![member, space, id]);
            } else {
                let _ = self.db.execute("insert or replace into own (member, space, id, value, base) values (?1, ?2, ?3, ?4, ?5)", params![member, space, id, value.to_string(), base.to_string()]);
            }
        }
        Ok(done)
    }

    /// A link token for a member: whoever opens the link in a browser sits as that member there. One per
    /// member; asking again gives the same one, and `fresh` replaces it, which ends every browser that
    /// came in by the old one. Only an owner hands them out.
    pub fn invite(&mut self, member: &str, fresh: bool) -> Result<String, Reject> {
        self.may("manage")?;
        if self.db.query_row("select 1 from member where id = ?1", params![member], |_| Ok(())).is_err() {
            return Err(Reject::new("unknown_entity", format!("there is no member {member}")).hint("`medium members` lists them"));
        }
        if !fresh {
            if let Ok(t) = self.db.query_row("select token from invite where member = ?1", params![member], |r| r.get::<_, String>(0)) {
                return Ok(t);
            }
        }
        let mut bytes = [0u8; 24];
        std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes)).map_err(|e| Reject::new("unavailable", format!("no randomness to make a link from: {e}")))?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.db.execute("insert or replace into invite (member, token) values (?1, ?2)", params![member, token]).map_err(sql)?;
        Ok(token)
    }

    /// The member a link token belongs to.
    pub fn invited(&self, token: &str) -> Option<String> {
        if token.len() != 48 {
            return None;
        }
        self.db.query_row("select i.member from invite i join member m on m.id = i.member where i.token = ?1", params![token], |r| r.get(0)).ok()
    }

    /// Notes that this connection's member is here now, and where. Written at most every twenty seconds.
    pub fn here_now(&self, space: &str) {
        let Some((m, _)) = self.seat() else { return };
        let _ = self.db.execute("insert into seen (member, at, space) values (?1, unixepoch('subsec'), ?2) on conflict (member) do update set at = excluded.at, space = excluded.space where seen.at < excluded.at - 20 or seen.space != excluded.space", params![m, space]);
    }

    /// The members here within the last minute and a half: (id, the space they are in).
    pub fn online(&self) -> Vec<(String, String)> {
        self.db.prepare("select s.member, s.space from seen s join member m on m.id = s.member where unixepoch('subsec') - s.at < 90 order by s.member").and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect())).unwrap_or_default()
    }

    /// The day it is here, as a count of days.
    pub fn today(&self) -> i64 {
        self.db.query_row("select cast(unixepoch('now', 'localtime') / 86400 as integer)", [], |r| r.get(0)).unwrap_or(0)
    }

    /// Notes that a member was at work on a day, and how many things they did in applications then.
    pub(crate) fn mark(&self, member: &str, day: i64, acts: i64) {
        let _ = self.db.execute("insert into day (member, day, n) values (?1, ?2, ?3) on conflict (member, day) do update set n = n + ?3", params![member, day, acts]);
    }

    /// Where each member stands, most points first. Points come from what the record already holds:
    /// BUILT for an application they asked for, one for each thing they did in an application (at most
    /// DAILY a day, so pressing a button over and over earns nothing), and USED each time someone else
    /// did something in an application they built, which is the measure that matters to an organisation.
    pub fn standings(&self) -> Vec<Standing> {
        let today = self.today();
        let mut all: Vec<Standing> = self.members().into_iter().map(|m| {
            let days: Vec<(i64, i64)> = self.db.prepare("select day, n from day where member = ?1 order by day").and_then(|mut q| q.query_map(params![m.id], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect())).unwrap_or_default();
            let used: i64 = self.db.query_row("select coalesce(sum(c.n), 0) from credit c where c.kind = 'act' and c.member != ?1 and c.space in (select space from credit where member = ?1 and kind = 'built')", params![m.id], |r| r.get(0)).unwrap_or(0);
            let points = BUILT * m.built.len() as i64 + days.iter().map(|d| d.1.min(DAILY)).sum::<i64>() + USED * used;
            // the longest run of days in a row, and the run that reaches today (or yesterday: today is not over)
            let (mut best, mut run, mut last) = (0, 0, i64::MIN);
            for (d, _) in &days {
                run = if *d == last + 1 { run + 1 } else { 1 };
                best = best.max(run);
                last = *d;
            }
            let streak = if last >= today - 1 { run } else { 0 };
            let level = LEVELS.iter().rposition(|l| points >= l.0).unwrap_or(0);
            let floor = LEVELS[level].0;
            let next = LEVELS.get(level + 1).map_or(0, |l| l.0);
            let earned = [m.built.len() >= 1, m.built.len() >= 3, used >= 10, best >= 5, m.acts >= 100];
            let badges: Vec<&'static str> = BADGES.iter().zip(earned).filter(|(_, e)| *e).map(|(b, _)| b.0).collect();
            let goal = match (next, BADGES.iter().zip(earned).find(|(_, e)| !*e)) {
                (0, Some((b, _))) => format!("Next: {}", b.1),
                (0, None) => "Everything earned".to_string(),
                (n, _) => format!("{} to {}", n - points, LEVELS[level + 1].1),
            };
            Standing { id: m.id, name: m.name, here: m.here, points, level: level as i64 + 1, title: LEVELS[level].1, floor, next, streak, best, used, badges, goal }
        }).collect();
        all.sort_by(|a, b| b.points.cmp(&a.points));
        all
    }
}

/// Points for an application built, the most a day of actions earns, and points each time someone else
/// uses what a member built.
pub const BUILT: i64 = 50;
pub const DAILY: i64 = 20;
pub const USED: i64 = 2;
/// Levels: the points each starts at, and its name.
pub const LEVELS: [(i64, &str); 5] = [(0, "Newcomer"), (20, "Regular"), (75, "Maker"), (200, "Craftsperson"), (500, "Pillar")];
/// Badges, in the order they are usually earned: the name, and how it is earned.
pub const BADGES: [(&str, &str); 5] = [
    ("First app", "build an application"),
    ("Three apps", "build three applications"),
    ("In use", "have others use what you built ten times"),
    ("Five days running", "be at work five days in a row"),
    ("Hundred actions", "do a hundred things in applications"),
];

#[derive(Clone, Debug)]
pub struct Standing {
    pub id: String,
    pub name: String,
    pub here: bool,
    pub points: i64,
    /// From 1.
    pub level: i64,
    pub title: &'static str,
    /// The points this level starts at, and the next one (0 at the top).
    pub floor: i64,
    pub next: i64,
    /// Days in a row up to now, and the longest run there has been.
    pub streak: i64,
    pub best: i64,
    /// How many times others did something in an application this member built.
    pub used: i64,
    pub badges: Vec<&'static str>,
    /// What to do next, in a few words.
    pub goal: String,
}

impl Standing {
    /// How far through the level, 0 to 1.
    pub fn progress(&self) -> f64 {
        if self.next == 0 { 1.0 } else { ((self.points - self.floor) as f64 / (self.next - self.floor) as f64).clamp(0.0, 1.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_seats_roles_and_credit() {
        let mut s = Store::memory(None).unwrap();
        // no members: everything is allowed, nothing is credited
        assert!(s.may("build").is_ok() && s.may("manage").is_ok());
        s.credit("crm", "built");
        assert!(s.members().is_empty());
        // the first member is the owner and is seated
        let ana = s.add_member("Ana Lima", Some("viewer")).unwrap();
        assert_eq!((ana.id.as_str(), ana.role.as_str(), ana.here), ("ana_lima", "owner", true));
        let rui = s.add_member("Rui", Some("viewer")).unwrap();
        assert_eq!(s.add_member("Rui", None).unwrap().id, "rui_2");
        s.credit("crm", "built");
        s.credit("crm", "act");
        s.credit("crm", "act");
        s.credit("crm", "built");
        let ana = s.members().into_iter().find(|m| m.id == "ana_lima").unwrap();
        assert_eq!((ana.built, ana.acts), (vec!["crm".to_string()], 2));
        assert_eq!(s.maker("crm").as_deref(), Some("Ana Lima"));
        // a viewer uses, and neither builds nor manages
        s.sit(&rui.id).unwrap();
        assert_eq!(s.may("build").unwrap_err().code, "not_allowed");
        assert_eq!(s.add_member("Eve", None).unwrap_err().code, "not_allowed");
        // a viewer at the window presses and types (a value), and does not alter what an application is made of
        let rev = s.commit(&serde_json::json!({"base": 0, "author": "claude", "ops": [{"op": "space", "space": "crm"}, {"op": "create", "space": "crm", "id": "q", "node": {"kind": "state", "value": ""}}]})).unwrap().revision;
        assert!(s.commit(&serde_json::json!({"base": rev, "author": crate::HUMAN, "ops": [{"op": "patch", "space": "crm", "id": "q", "fields": {"value": "typed"}}]})).is_ok());
        assert_eq!(s.commit(&serde_json::json!({"base": rev + 1, "author": crate::HUMAN, "ops": [{"op": "patch", "space": "crm", "id": "q", "fields": {"label": "x"}}]})).unwrap_err().code, "not_allowed");
        assert_eq!(s.commit(&serde_json::json!({"base": rev + 1, "author": crate::HUMAN, "ops": [{"op": "delete", "space": "crm", "id": "q"}]})).unwrap_err().code, "not_allowed");
        // an owner changes roles; the last owner stays one
        s.sit("ana_lima").unwrap();
        s.set_role(&rui.id, "builder").unwrap();
        assert_eq!(s.set_role("ana_lima", "viewer").unwrap_err().code, "not_allowed");
        assert_eq!(s.remove_member("ana_lima").unwrap_err().code, "not_allowed");
        s.remove_member("rui_2").unwrap();
        assert_eq!(s.members().len(), 2);
    }

    #[test]
    fn a_link_seats_a_browser_as_its_member() {
        let mut s = Store::memory(None).unwrap();
        s.add_member("Ana", None).unwrap();
        s.add_member("Rui", Some("viewer")).unwrap();
        let t = s.invite("rui", false).unwrap();
        assert_eq!((t.len(), s.invite("rui", false).unwrap() == t), (48, true));
        assert_eq!(s.invited(&t).as_deref(), Some("rui"));
        assert_eq!(s.invited("nope"), None);
        // acting as Rui: his role holds and his actions are his, while Ana stays seated at the machine
        s.act_as(Some("rui"));
        assert_eq!(s.seat().unwrap().0, "rui");
        assert_eq!(s.may("build").unwrap_err().code, "not_allowed");
        assert_eq!(s.invite("ana", false).unwrap_err().code, "not_allowed");
        s.credit("crm", "act");
        s.act_as(None);
        assert_eq!(s.seat().unwrap().0, "ana");
        assert_eq!(s.members().iter().find(|m| m.id == "rui").unwrap().acts, 1);
        // a fresh link ends the old one; a removed member's link is gone
        let t2 = s.invite("rui", true).unwrap();
        assert!(t2 != t && s.invited(&t).is_none() && s.invited(&t2).is_some());
        s.remove_member("rui").unwrap();
        assert!(s.invited(&t2).is_none());
    }

    #[test]
    fn two_members_in_one_application_keep_their_own_view_and_share_its_records() {
        let mut s = Store::memory(None).unwrap();
        s.add_member("Ana", None).unwrap();
        s.add_member("Rui", None).unwrap();
        let rev = s.commit(&json!({"base": 0, "author": "claude", "ops": [
            {"op": "space", "space": "crm"},
            {"op": "create", "space": "crm", "id": "screen", "node": {"kind": "state", "value": "deals"}},
            {"op": "create", "space": "crm", "id": "draft", "node": {"kind": "state", "value": ""}},
            {"op": "create", "space": "crm", "id": "deals", "node": {"kind": "state", "shape": ["list", ["row", ["title", "text"]]], "value": ["list"]}},
            {"op": "create", "space": "crm", "id": "nav", "node": {"kind": "text", "x": 0, "y": 0, "text": "Contacts", "action": ["set", "screen", "contacts"]}},
            {"op": "create", "space": "crm", "id": "add", "node": {"kind": "text", "x": 0, "y": 20, "text": "Add", "action": ["do", ["set", "deals", ["append", ["@", "deals", "value"], ["list", ["@", "draft", "value"]]]], ["set", "draft", ""]]}}
        ]})).unwrap().revision;
        let value = |s: &Store, id: &str, own: bool| { let (_, mut w) = s.read().unwrap(); if own { s.own_view(&mut w); } w.space("crm").unwrap()[id]["value"].clone() };
        let press = |s: &mut Store, id: &str| { let r = s.rev(); s.commit(&json!({"base": r, "author": crate::HUMAN, "ops": [{"op": "activate", "space": "crm", "id": id}]})).unwrap() };
        let typed = |s: &mut Store, t: &str| { let r = s.rev(); s.commit(&json!({"base": r, "author": crate::HUMAN, "ops": [{"op": "patch", "space": "crm", "id": "draft", "fields": {"value": t}}]})).unwrap() };
        // Rui goes to another screen: his view moves, the world's and Ana's do not
        s.act_as(Some("rui"));
        press(&mut s, "nav");
        assert_eq!((value(&s, "screen", true), value(&s, "screen", false)), (json!("contacts"), json!("deals")));
        // typing is his alone and writes no revision
        let before = s.rev();
        typed(&mut s, "Halo audit");
        assert_eq!((s.rev(), value(&s, "draft", true), value(&s, "draft", false)), (before, json!("Halo audit"), json!("")));
        // adding uses what he typed, changes the shared list for everyone, and clears his field
        press(&mut s, "add");
        assert_eq!(value(&s, "deals", false), json!(["list", ["list", "Halo audit"]]));
        assert_eq!((value(&s, "draft", true), value(&s, "draft", false), value(&s, "screen", true)), (json!(""), json!(""), json!("contacts")));
        // Ana sees the deal, on her own screen, with her own field
        s.act_as(Some("ana"));
        assert_eq!((value(&s, "screen", true), value(&s, "deals", true)), (json!("deals"), json!(["list", ["list", "Halo audit"]])));
        typed(&mut s, "Lumen rebrand");
        press(&mut s, "add");
        assert_eq!(value(&s, "deals", false), json!(["list", ["list", "Halo audit"], ["list", "Lumen rebrand"]]));
        // when the world changes a value under a member's own one, the world's is what they see
        s.act_as(None);
        let r = s.rev();
        s.commit(&json!({"base": r, "author": "claude", "ops": [{"op": "patch", "space": "crm", "id": "screen", "fields": {"value": "home"}}]})).unwrap();
        s.act_as(Some("rui"));
        assert_eq!(value(&s, "screen", true), json!("home"));
        let _ = rev;
    }

    #[test]
    fn standing_comes_from_what_was_built_done_and_used() {
        let mut s = Store::memory(None).unwrap();
        assert!(s.standings().is_empty());
        s.add_member("Ana", None).unwrap();
        let rui = s.add_member("Rui", Some("viewer")).unwrap();
        let me = |s: &Store, id: &str| s.standings().into_iter().find(|m| m.id == id).unwrap();
        assert_eq!((me(&s, "ana").points, me(&s, "ana").title, me(&s, "ana").streak), (0, "Newcomer", 0));
        // building counts once, and marks the day
        s.credit("crm", "built");
        s.credit("crm", "built");
        let a = me(&s, "ana");
        assert_eq!((a.points, a.level, a.title, a.streak, a.badges.clone()), (50, 2, "Regular", 1, vec!["First app"]));
        assert_eq!((a.floor, a.next), (20, 75));
        assert!((a.progress() - 30.0 / 55.0).abs() < 1e-9);
        // a day of pressing earns at most DAILY
        for _ in 0..30 { s.credit("crm", "act"); }
        assert_eq!(me(&s, "ana").points, 50 + DAILY);
        // someone else using what Ana built is worth more to her than to them
        s.sit(&rui.id).unwrap();
        for _ in 0..10 { s.credit("crm", "act"); }
        assert_eq!(me(&s, "rui").points, 10);
        let a = me(&s, "ana");
        assert_eq!((a.used, a.points), (10, 50 + DAILY + 10 * USED));
        assert!(a.badges.contains(&"In use"));
        assert_eq!(s.standings()[0].id, "ana");
        // days in a row: a gap ends the run, the longest one is kept
        let t = s.today();
        for d in [t - 9, t - 8, t - 7, t - 6, t - 5, t - 2, t - 1] { s.mark("rui", d, 0); }
        let r = me(&s, "rui");
        assert_eq!((r.streak, r.best), (3, 5));
        assert!(r.badges.contains(&"Five days running"));
        s.db.execute("delete from day where member = 'rui' and day >= ?1", params![t - 1]).unwrap();
        assert_eq!(me(&s, "rui").streak, 0);
    }
}
