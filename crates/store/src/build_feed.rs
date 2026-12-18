//! Ephemeral build telemetry. One replaceable row per section, outside the
//! world log, so progress cannot cause a layout reload or a history entry.
use super::*;

#[derive(Clone,Debug)]
pub struct Step {
    pub ask:i64, pub space:String, pub anchor:String, pub author:String,
    pub title:String, pub status:String, pub detail:String, pub age:f64,
}

impl Store {
    pub fn build_step(&self, ask:i64, space:&str, anchor:&str, author:&str, title:&str, status:&str, detail:&str) {
        let clean=|s:&str|s.chars().filter(|c|!c.is_control()).take(72).collect::<String>();
        // Telemetry failure must never fail a build.
        let _=self.db.execute("INSERT INTO build_feed VALUES(?1,?2,?3,?4,?5,?6,?7,unixepoch('subsec'))
            ON CONFLICT(ask,anchor) DO UPDATE SET space=excluded.space,author=excluded.author,title=excluded.title,
            status=excluded.status,detail=excluded.detail,at=excluded.at
            WHERE space!=excluded.space OR author!=excluded.author OR status!=excluded.status OR detail!=excluded.detail OR title!=excluded.title",
            params![ask,space,anchor,author,clean(title),status,clean(detail)]);
    }

    pub fn build_steps(&self, ask:i64)->Vec<Step>{
        let Ok(mut stmt)=self.db.prepare_cached("SELECT space,anchor,author,title,status,detail,unixepoch('subsec')-at
            FROM build_feed WHERE ask=? AND EXISTS(SELECT 1 FROM ask WHERE id=build_feed.ask AND status='working')
            ORDER BY anchor LIMIT 96") else{return vec![]};
        let Ok(rows)=stmt.query_map([ask],|r|Ok(Step{ask,space:r.get(0)?,anchor:r.get(1)?,author:r.get(2)?,
            title:r.get(3)?,status:r.get(4)?,detail:r.get(5)?,age:r.get(6)?})) else{return vec![]};
        rows.flatten().collect()
    }
}

#[test]
fn status_is_scoped_replaceable_and_does_not_change_the_world(){
    let mut s=Store::memory(None).unwrap();
    let rev=s.head().unwrap();
    let id=s.add_ask("origin","Example").unwrap();
    s.set_ask(id,"working","test").unwrap();
    for status in ["active","repair","done"]{
        s.build_step(id,"example","r_list","ada","Customer\nlist",status,"Checking");
    }
    let steps=s.build_steps(id);
    assert_eq!(steps.len(),1);
    assert_eq!(steps[0].status,"done");
    assert_eq!(steps[0].title,"Customerlist");
    assert!(s.build_steps(id+1).is_empty());
    assert_eq!(s.head().unwrap(),rev);
    s.set_ask(id,"stopped","test").unwrap();
    assert!(s.build_steps(id).is_empty());
}
