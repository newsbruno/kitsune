//! A single all-day event. No alarms, attendees, remote links or meeting requests.
use super::*;
use std::path::{Path,PathBuf};

pub(super) const INIT:&str="CREATE TABLE IF NOT EXISTS calendar_exports(
    task TEXT, version INTEGER, day TEXT, uid TEXT UNIQUE NOT NULL, stamp TEXT NOT NULL,
    PRIMARY KEY(task,version,day));";

fn day(db:&Connection,value:&str)->Result<String,Reject>{
    let valid=value.len()==10 && value.bytes().enumerate().all(|(i,b)|
        if i==4 || i==7{b==b'-'}else{b.is_ascii_digit()});
    if !valid || value.starts_with("0000") || !db.query_row(
        "SELECT date(?1,'+0 days') IS ?1",[value],|row|row.get::<_,bool>(0)).map_err(sql)?{
        return Err(invalid("Use a real date in YYYY-MM-DD format."))
    }
    Ok(value.replace('-',""))
}

fn event(uid:&str,stamp:&str,date:&str,title:&str)->String{
    let mut output=format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Kitsune//Follow-ups//EN\r\nBEGIN:VEVENT\r\nUID:{uid}@kitsune.local\r\nDTSTAMP:{stamp}\r\nDTSTART;VALUE=DATE:{date}\r\nCLASS:PRIVATE\r\nTRANSP:TRANSPARENT\r\n");
    let mut line=String::from("SUMMARY:");
    for ch in title.chars(){
        let escape=matches!(ch, '\\'|','|';');
        if line.len()+ch.len_utf8()+usize::from(escape)>75{
            output.push_str(&line);
            output.push_str("\r\n");
            line=" ".into();
        }
        if escape{line.push('\\')}
        line.push(ch);
    }
    output.push_str(&line);
    output.push_str("\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
    output
}

fn eligible(db:&Connection,task:&str)->Result<(i64,String),Reject>{
    let (version,title):(i64,String)=db.query_row(
        "SELECT t.version,json_extract(t.body,'$.title') FROM records t
         JOIN records d ON d.kind='deal' AND d.id=json_extract(t.body,'$.deal')
         WHERE t.kind='task' AND t.id=? AND json_type(t.body,'$.done')='false'
         AND json_type(d.body,'$.open')='true' AND json_type(t.body,'$.title')='text'
         AND json_extract(t.body,'$.contact')=json_extract(d.body,'$.contact')",
         [task],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(sql)?
        .ok_or_else(||invalid("Choose an open task linked to an open deal for the same contact."))?;
    let title=title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() || title.chars().any(char::is_control) || title.chars().count()>160{
        return Err(invalid("Use a task title between 1 and 160 characters."))
    }
    Ok((version,title))
}

impl Store{
    pub fn calendar_preview(&self,at:i64,id:&str)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(true)?;
        check_base(&tx,&json!({"at":at}))?;
        let (version,title)=eligible(&tx,id)?;
        let (tomorrow,week):(String,String)=tx.query_row(
            "SELECT date('now','localtime','+1 day'),date('now','localtime','+7 days')",[],|r|Ok((r.get(0)?,r.get(1)?))).map_err(sql)?;
        Ok(json!({"id":id,"at":at,"version":version,"title":title,"tomorrow":tomorrow,"week":week}))
    }

    pub fn calendar_export(&mut self,at:i64,task:&str,date:&str,folder:&Path)->Result<PathBuf,Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(true)?;
        check_base(&tx,&json!({"at":at}))?;
        let (version,title)=eligible(&tx,task)?;
        let date=day(&tx,date)?;
        tx.execute("INSERT OR IGNORE INTO calendar_exports VALUES(?,?,?,lower(hex(randomblob(16))),strftime('%Y%m%dT%H%M%SZ','now'))",
            params![task,version,date]).map_err(sql)?;
        let (uid,stamp):(String,String)=tx.query_row("SELECT uid,stamp FROM calendar_exports WHERE task=? AND version=? AND day=?",
            params![task,version,date],|r|Ok((r.get(0)?,r.get(1)?))).map_err(sql)?;
        let tmp=studio::new_id(&tx,"calendar")?;
        tx.commit().map_err(sql)?;
        let file=format!("Follow-up-{date}-{uid}.ics");
        delivery::publish(folder,&file,&event(&uid,&stamp,&date,&title),&tmp)
            .map_err(|_|invalid("Could not verify the calendar file. Check the folder for a conflicting file."))?;
        Ok(folder.join(file))
    }
}

#[test]
fn export_is_private_stable_and_checked_again(){
    let mut db=Store::memory(None).unwrap();
    db.initialize_studio().unwrap();
    let folder=std::env::temp_dir().join(studio::new_id(&db.db,"calendar").unwrap());
    for id in ["T1","T2"]{assert!(db.calendar_preview(1,id).is_err())}
    assert!(db.calendar_export(1,"T3","2027-02-29",&folder).is_err());
    assert!(!folder.exists());
    let path=db.calendar_export(1,"T3","2028-02-29",&folder).unwrap();
    assert_eq!(path,db.calendar_export(1,"T3","2028-02-29",&folder).unwrap());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(),1);
    let text=std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("DTSTART;VALUE=DATE:20280229\r\n"));
    assert!(text.contains("SUMMARY:Confirm hosting plan\r\n"));
    std::fs::write(&path,"conflict").unwrap();
    assert!(db.calendar_export(1,"T3","2028-02-29",&folder).is_err());
    let req=db.follow_up_draft("D1",1).unwrap();
    db.record_write(&req,false).unwrap();
    assert!(db.calendar_export(1,"T3","2028-03-02",&folder).is_err());
    db.add_member("Owner",None).unwrap();
    let viewer=db.add_member("Visitor",Some("viewer")).unwrap();
    db.act_as(Some(&viewer.id));
    assert!(db.calendar_export(2,"T3","2028-03-02",&folder).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn folds_utf8_without_introducing_properties(){
    let title=format!("{}; test, \\","São Paulo 🦊".repeat(10));
    let body=event("test","20261214T140000Z","20261215",&title);
    assert!(body.split("\r\n").all(|line|line.len()<=75));
    assert!(body.replace("\r\n ","").contains(r"\; test\, \\"));
}
