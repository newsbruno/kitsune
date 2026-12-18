//! Native, trusted controls. World actions cannot accept record proposals.
use super::*;
#[path="flow.rs"] mod flow;
#[path="columns.rs"] mod columns;
use medium_kernel::Reject;
use medium_store::records::{Area,Process};

#[derive(Default,PartialEq)]
enum Panel {
    #[default]
    Home, Calendar, Hours, LogTime(String), Receipts, Directory, Design, Confirm, Board, Entry(Option<String>),
}
use std::fmt::Write;

#[derive(Clone)]
pub(super) enum Action {
    NextGap, TrackGaps, Live(&'static str), FlowStart(usize), FlowBilling(usize), FlowTab(&'static str), FlowPage(usize), FlowFocus(usize), FlowNew(Area),
    FlowEdit, FlowApp, FlowPreview, FlowSave, FlowMatch, FlowMap, FlowColumn(usize), FlowUse,
    Schedule(String,usize), Date(bool), SaveCalendar, OpenCalendar, ShowCalendar,
    PracticeHours, Hours, EnableHours, LogTime(String), PreviewTime, Receipts, ToggleReceipt, Deliver(i64), RevealReceipts,
    Custom, Directory, Outstanding, Pending, Board(String), Entry(Option<String>), Link, Confirm, Install, Edit,
    Guide, Pick(Area), Switch(Area), Extract, CancelExtract, Assign,
    New, Focus(usize), Save, Follow(String,i64), Open, Sample, Close, Refresh, Draft(&'static str,i64), Submit, Review(usize),
    FreshAutomation, Automation, SetAutomation(bool), Insights,Back, Page(usize), Decide(i64,bool),
}

pub(super) struct GapReview {
    pub path:PathBuf,
    pub stamp:String,
    pub options:Vec<gaps::Gap>,
}

fn missing(report:&J,p:&Process)->usize{
    report["watches"][&p.key]["rows"].as_array().into_iter().flatten()
        .filter(|r|r["status"]=="missing").count()
}

#[derive(Default)]
pub(super) struct WorkflowSummary {
    pub rules:Vec<(String,String)>,
    pub label:Option<String>,
}

impl WorkflowSummary {
    pub fn read(store:&Store)->Result<Self,Reject>{
        let report=store.record_watch()?;
        let flows=store.processes(&report)?;
        let mut total=0;
        let mut open=0;
        let mut field="";
        for p in &flows {
            let n=missing(&report,p);
            if n>0 {total+=n;open+=1;field=&p.requirement;}
        }
        let label=match open {
            0=>None,
            1=>Some(format!("{field} · {total} missing")),
            _=>Some(format!("{total} missing across {open} workflows")),
        };
        let rules=flows.iter().map(|p|(p.subject.to_lowercase(),p.requirement.to_lowercase())).collect();
        Ok(Self{rules,label})
    }
}

#[derive(Default)]
pub(super) struct Desk {
    gaps:Option<GapReview>,
    flow:Option<flow::Flow>,
    sample: Option<Store>,
    area:Area,
    panel:Panel,
    flows:Vec<Process>,
    current:String,
    references:HashMap<String,String>,
    guide:bool,
    brief:String,
    agent:Option<String>,
    request:Option<intake::Request>,
    assigning:Option<(String,i64)>,
    person:String,
    question:bool,
    extracted:bool,
    form:Option<[String;4]>,
    company:Option<String>,
    owners:HashMap<String,String>,
    labels:HashMap<String,(String,String)>,
    owner:bool,
    workflow:J,
    event:J,
    exported:bool,
    receipts:Vec<J>,
    export_receipt:bool,
    configuring:bool,
    focus:usize,
    caret:usize,
    select:bool,
    report:J,
    pending:Vec<J>,
    preview:Option<(J,J)>,
    review:Option<usize>,
    page:usize,
    note:String,
    detail:Vec<String>,
}

impl Desk {
    fn begin_form(&mut self,area:Area,mut fields:[String;4],extracted:bool) {
        self.area=area;
        self.guide=false;
        self.extracted=extracted;
        if let Some(company)=&self.company {fields[0]=company.clone();}
        self.focus=fields.iter().position(|s|s.trim().is_empty()).unwrap_or(usize::from(self.company.is_some()));
        self.question=fields.iter().any(|s|s.trim().is_empty());
        self.form=Some(fields);
        self.caret=usize::MAX;
        self.select=false;
    }

    fn design(&mut self,fields:[String;4],ai:bool) {
        self.begin_form(Area::Sales,fields,ai);
        self.panel=Panel::Design;
    }

    fn priority(&self)->Option<&Process>{
        let count=|p:&Process|missing(&self.report,p);
        let threshold=self.recommendation().map(|a|self.outstanding(a)).unwrap_or(0);
        self.flows.iter().filter(|p|count(p)>threshold).max_by_key(|p|count(p))
    }

    fn consume_answer(&mut self,result:Result<String,&'static str>) {
        if let Some(f)=result.as_ref().ok().and_then(|t|intake::custom(&self.brief,t)) {
            if self.company.as_ref().is_some_and(|c|!f[0].is_empty() && *c!=f[0]){
                self.note="Check the company name before continuing.".into();
                return
            }
            self.design(f,true);
            self.note="AI draft. Check the rule and fill in any missing details.".into();
            return
        }
        match result.and_then(|text|intake::parse(&self.brief,&text)) {
            Ok((area,fields))=>{
                if let Some(known)=&self.company {
                    if !fields[0].is_empty() && &fields[0]!=known {
                        self.note="That company differs from the current workspace. Check your description.".into();
                        return;
                    }
                }
                self.begin_form(area,fields,true);
                self.note="AI draft only. Check every field before saving.".into();
            }
            Err(e)=>self.note=e.into(),
        }
    }

    pub(super) fn poll_intake(&mut self)->bool {
        let Some(result)=self.request.as_mut().and_then(intake::Request::poll) else{return false};
        self.request=None;
        self.consume_answer(result);
        true
    }

    fn active(&self,area:Area)->bool {
        self.report["watches"][area.key()]["rule"].is_object()
    }

    fn outstanding(&self,area:Area)->usize {
        self.report["watches"][area.key()]["rows"].as_array().into_iter().flatten().filter(|row|row["status"]!="covered").count()
    }

    fn recommendation(&self)->Option<Area> {
        Area::ALL.into_iter().filter(|a|self.active(*a) && self.outstanding(*a)>0)
            .max_by_key(|a|self.outstanding(*a))
    }

    pub(super) fn input(&mut self,key:&Key,text:Option<&str>,mods:ModifiersState) {
        if let Some(f)=self.flow.as_mut(){f.key(key,text,mods);return}
        if self.gaps.is_some() && self.company.is_some(){return}
        if self.request.is_some() || self.panel==Panel::Confirm {return}
        if self.panel==Panel::Calendar && self.exported{return}
        if self.gaps.is_some() || self.panel==Panel::Calendar || self.guide || self.assigning.is_some() || matches!(self.panel,Panel::Entry(_)|Panel::LogTime(_)) {
            let (value,limit)=if self.guide {(&mut self.brief,260)} else {(&mut self.person,64)};
            let prior=value.clone();
            edit_keys(value,&mut self.caret,&mut self.select,key,text,mods.super_key()||mods.control_key(),mods.alt_key(),mods.shift_key(),false);
            if value.chars().count()>limit {
                *value=prior;
                self.caret=usize::MAX;
                self.note=format!("Input too long. Use up to {limit} characters.");
            } else if *value!=prior {self.note.clear();}
            return;
        }
        if let Some(f)=self.form.as_mut() {
            if matches!(key,Key::Named(NamedKey::Tab|NamedKey::Enter)) {
                let min=usize::from(self.company.is_some());
                self.focus=if mods.shift_key() {if self.focus==min{3}else{self.focus-1}}
                    else if self.focus==3 {min}else{self.focus+1};
                self.caret=usize::MAX;
                self.select=false;
            }else{
                let field=&mut f[self.focus];
                edit_keys(field,&mut self.caret,&mut self.select,key,text,mods.super_key()||mods.control_key(),mods.alt_key(),mods.shift_key(),false);
                if field.chars().count()>64 {
                    *field=field.chars().take(64).collect();
                    self.caret=64;
                    self.note="Fields are limited to 64 characters. Check the value before saving.".into();
                }
            }
        }
    }

    fn load(&mut self, db:&Store) -> Result<(),Reject> {
        self.panel=Panel::Home;
        self.flows.clear();
        self.references.clear();
        self.form=None;
        self.guide=false;
        self.question=false;
        self.extracted=false;
        self.request=None;
        self.brief.clear();
        self.assigning=None;
        self.person.clear();
        self.company=None;
        self.labels.clear();
        self.owners.clear();
        self.owner=false;
        self.configuring=false;
        self.workflow=J::Null;
        self.event=J::Null;
        self.exported=false;
        self.receipts.clear();
        self.export_receipt=false;
        self.pending.clear();
        self.preview=None;
        self.review=None;
        self.page=0;
        self.detail.clear();
        self.report=J::Null;
        self.report=db.record_watch()?;
        self.flows=db.processes(&self.report)?;
        self.flows.sort_by_cached_key(|p| (std::cmp::Reverse(missing(&self.report,p)),p.subject.clone(),p.requirement.clone()));
        if !self.flows.is_empty() || Area::ALL.iter().any(|a|self.active(*a)) {
            if !self.active(self.area){
                self.area=self.recommendation().or_else(||Area::ALL.into_iter().find(|a|self.active(*a))).unwrap_or_default();
            }
            if self.active(Area::Projects) {
                self.owners=db.assignment_names(self.report["at"].as_i64().unwrap())?;
            }
            self.labels=db.deal_labels(self.report["at"].as_i64().unwrap()).unwrap_or_default();
            if let Ok(q)=db.record_query(&json!({"type":"organization","where":{"id":"profile"},"at":self.report["at"]})) {
                self.company=q["rows"][0]["fields"]["name"].as_str().map(str::to_string);
            }
        }
        if db.may("manage").is_ok() {
            self.owner=true;
            self.workflow=db.sales_workflow()?;
            self.receipts=db.test_receipts()?.as_array().cloned().unwrap_or_default();
            self.pending=db.record_reviews()?["pending"].as_array().cloned().unwrap_or_default();
        }
        if !self.flows.is_empty() && !self.active(self.area) {self.panel=Panel::Directory}
        if self.flows.iter().any(|p|p.key==self.current) {
            self.open_board(db,self.current.clone())?;
        } else {self.current.clear()}
        Ok(())
    }

    fn open_board(&mut self,db:&Store,key:String)->Result<(),Reject>{
        if !self.flows.iter().any(|p|p.key==key){return Err(Reject::new("invalid","Unknown workflow"))}
        let mut references=HashMap::new();
        let mut q=json!({"type":format!("{key}_proof"),"where":{"active":true},"at":self.report["at"],"limit":100});
        for _ in 0..5 {
            let result=db.record_query(&q)?;
            for row in result["rows"].as_array().into_iter().flatten(){
                if let (Some(id),Some(text))=(row["id"].as_str(),row["fields"]["reference"].as_str()){
                    references.insert(id.to_string(),text.to_string());
                }
            }
            if result["next"].is_null(){break}
            q["after"]=result["next"].clone();
        }
        if let Some(rows)=self.report["watches"][&key]["rows"].as_array_mut(){
            rows.sort_by_cached_key(|r|(r["status"]!="missing",r["fields"]["title"].as_str().unwrap_or("").to_lowercase()));
        }
        self.references=references;
        self.current=key;
        self.panel=Panel::Board;
        self.guide=false;
        self.page=0;
        Ok(())
    }

    fn perform(&mut self, main:&mut Store, action:Action) -> Result<(),Reject> {
        self.note.clear();
        match action {
            Action::PracticeHours if self.sample.is_some()=>{
                let mut db=Store::memory(None)?;
                db.save_work(0,Area::Projects,["Northstar Design","Alex","Website redesign","40"])?;
                db.enable_hours(1)?;
                let id=db.record_watch()?["watches"]["scope"]["rows"][0]["id"].as_str().unwrap().to_owned();
                let first=db.hours_draft(2,&id,36)?;
                db.record_write(&first,false)?;
                self.current.clear();
                self.load(&db)?;
                self.area=Area::Projects;
                self.panel=Panel::Hours;
                self.sample=Some(db);
                self.note="Practice only. Log 6 hours to see what happens when you exceed 40.".into();
                return Ok(())
            }
            Action::FreshAutomation if self.configuring && self.sample.is_some()=>{
                let mut demo=Store::memory(None)?;
                demo.initialize_studio()?;
                demo.set_sales_workflow(demo.record_cursor()?,true)?;
                self.load(&demo)?;
                self.sample=Some(demo);
                self.note="Temporary practice. Choose Review next to see the draft for Packaging.".into();
                return Ok(())
            }
            Action::Sample => {
                // The tutorial never seeds a user's company, even on first launch.
                let mut db=Store::open(&db_path().with_extension("tutorial.db"),None)?;
                db.initialize_studio()?;
                self.area=Area::Sales;
                self.sample=Some(db);
            }
            Action::Open | Action::Guide => self.sample=None,
            _=>{}
        }
        let mut sample=self.sample.take();
        let tutorial=sample.is_some();
        let db=sample.as_mut().unwrap_or(main);
        let result=self.update(db,tutorial,action);
        self.sample=sample;
        result
    }

    fn update(&mut self, db:&mut Store, tutorial:bool, action:Action) -> Result<(),Reject> {
        let at=self.report["at"].as_i64().unwrap_or(-1);
        match action {
            Action::NextGap if self.gaps.is_some()=>{
                self.gaps.as_mut().unwrap().options.rotate_left(1);
                self.page=0;
                return Ok(())
            }
            Action::TrackGaps if self.gaps.is_some() && self.owner && !tutorial=>{
                let review=self.gaps.as_ref().unwrap();
                if review.stamp.is_empty() || medium_store::links::stamp(&review.path)!=review.stamp{
                    return Err(Reject::new("source","File changed. Remove it and drop the current copy to review again."))
                }
                let g=&review.options[0];
                let org=self.company.as_deref().unwrap_or(&self.person);
                let p=db.track_gaps(at,org,&g.key,&g.field,&g.ids)?;
                self.gaps=None;
                self.current=p.key;
                self.load(db)?;
                self.note="Workflow ready. Existing IDs and their evidence were preserved.".into();
                return Ok(())
            }
            Action::Schedule(deal,index) if self.owner=>{
                let ids=self.report["watches"]["follow_up"]["rows"].as_array()
                    .and_then(|rows|rows.iter().find(|r|r["id"]==deal && r["status"]=="covered"))
                    .and_then(|r|r["evidence"]["confirmed"].as_array())
                    .ok_or_else(||Reject::new("changed","Refresh to see open follow-ups."))?;
                let id=ids.get(index).and_then(J::as_str).ok_or_else(||Reject::new("changed","Refresh this deal."))?;
                let mut event=db.calendar_preview(at,id)?;
                event["deal"]=json!(deal);
                event["index"]=json!(index);
                event["count"]=json!(ids.len());
                self.person=event["tomorrow"].as_str().unwrap().to_owned();
                self.event=event;
                self.panel=Panel::Calendar;
                self.exported=false;
                self.select=true;self.caret=usize::MAX;
                return Ok(())
            }
            Action::Date(week) if self.panel==Panel::Calendar && !self.exported=>{
                self.person=self.event[if week{"week"}else{"tomorrow"}].as_str().unwrap().into();
                self.select=true;self.caret=usize::MAX;
                return Ok(())
            }
            Action::SaveCalendar|Action::OpenCalendar|Action::ShowCalendar if self.panel==Panel::Calendar && self.owner=>{
                let folder=db_path().with_file_name(if tutorial{"Practice calendar"}else{"Calendar exports"});
                let id=self.event["id"].as_str().ok_or_else(||Reject::new("changed","Select a task first."))?;
                let path=db.calendar_export(at,id,self.person.trim(),&folder)?;
                self.exported=true;
                if matches!(action,Action::SaveCalendar){
                    self.note="Calendar file saved. Open it to choose a calendar and confirm import.".into();
                    return Ok(())
                }
                let show=matches!(action,Action::ShowCalendar);
                #[cfg(not(test))]
                {
                    let mut cmd=std::process::Command::new("/usr/bin/open");
                    if show{cmd.arg("-R");}else{cmd.args(["-a","Calendar"]);}
                    let mut child=cmd.arg(&path).spawn().map_err(|_|Reject::new("calendar","Could not open the calendar file."))?;
                    std::thread::spawn(move||{let _=child.wait();});
                }
                #[cfg(test)]
                assert!(path.is_file());
                self.note=if show{"File saved in the calendar export folder."}else{"Confirm in Calendar. Check for an existing event before importing."}.into();
                return Ok(())
            }
            Action::Hours if !tutorial && self.active(Area::Projects)=>{
                self.current.clear();
                self.load(db)?;
                self.area=Area::Projects;
                self.panel=Panel::Hours;
                return Ok(())
            }
            Action::EnableHours if !tutorial && self.owner && self.panel==Panel::Hours=>{
                db.enable_hours(at)?;
                return self.update(db,false,Action::Hours)
            }
            Action::LogTime(id) if self.panel==Panel::Hours && self.owner=>{
                self.panel=Panel::LogTime(id);
                self.person.clear();self.select=false;self.caret=0;
                return Ok(())
            }
            Action::PreviewTime if self.owner=>{
                if let Panel::LogTime(id)=&self.panel{
                    let hours=self.person.trim().parse::<u64>().unwrap_or(0);
                    let req=db.hours_draft(at,id,hours)?;
                    let sim=db.record_simulate(&req)?;
                    let row=sim["after"]["scope"]["rows"].as_array().and_then(|rows|rows.iter().find(|r|r["id"]==*id))
                        .ok_or_else(||Reject::new("limit","Cannot verify this time entry. Check the report limits."))?;
                    if row["status"]=="over"{self.note="This goes over the agreement. Check with the client before more work.".into();}
                    self.preview=Some((req,sim));
                    self.panel=Panel::Home;
                }
                return Ok(())
            }
            Action::Receipts if self.owner && !tutorial=>{
                self.load(db)?;
                self.panel=Panel::Receipts;
                return Ok(())
            }
            Action::ToggleReceipt if !tutorial && self.review.is_some()=>{
                self.export_receipt=!self.export_receipt;
                return Ok(())
            }
            Action::Deliver(id) if !tutorial && self.owner && self.panel==Panel::Receipts=>{
                let result=db.deliver_test_receipt(id);
                self.receipts=db.test_receipts()?.as_array().cloned().unwrap_or_default();
                self.note=match result{Ok(_)=>"Receipt verified. No duplicate was created.".into(),Err(e)=>e.message};
                return Ok(())
            }
            Action::RevealReceipts if self.owner && !tutorial && self.panel==Panel::Receipts=>{
                let dir=db_path().with_file_name("Test receipts");
                #[cfg(not(test))]
                if dir.is_dir(){
                    if let Ok(mut child)=std::process::Command::new("/usr/bin/open").arg(dir).spawn(){
                        std::thread::spawn(move||{let _=child.wait();});
                        return Ok(())
                    }
                }
                #[cfg(test)]
                assert!(dir.is_dir());
                self.note="The Test receipts folder is not available.".into();
                return Ok(())
            }
            Action::Back if tutorial && self.area==Area::Projects && self.panel!=Panel::Hours=>{
                self.load(db)?;
                self.panel=Panel::Hours;
                return Ok(())
            }
            Action::Automation if self.owner=>{
                self.configuring=true;
                return Ok(())
            }
            Action::SetAutomation(on) if self.configuring && self.owner=>{
                db.set_sales_workflow(at,on)?;
                self.load(db)?;
                self.note=if !on{"Paused. Any unapproved automatic draft was withdrawn."}
                    else if self.workflow["proposal"].is_number(){"A follow-up is ready. Choose Review next to check the exact task."}
                    else{"Watching open deals. New drafts will appear here for review."}.into();
                return Ok(())
            }
            Action::Pending if !tutorial=>{
                self.current.clear();
                self.load(db)?;
                if !self.pending.is_empty(){return self.update(db,false,Action::Review(0))}
                self.note="There are no pending changes.".into();
                return Ok(())
            }
            Action::Outstanding if !tutorial=>{
                self.current.clear();
                self.load(db)?;
                let n=self.flows.iter().take_while(|p|missing(&self.report,p)>0).count();
                if n==1{return self.open_board(db,self.flows[0].key.clone())}
                if !self.flows.is_empty(){self.panel=Panel::Directory;}
                if n==0{self.note="No missing evidence in the latest results.".into();}
                return Ok(())
            }
            Action::Directory if !tutorial=>{
                self.current.clear();
                self.load(db)?;
                self.panel=Panel::Directory;
                return Ok(())
            }
            Action::Board(key) if !tutorial=>return self.open_board(db,key),
            Action::Custom if self.owner && !tutorial=>{
                let parsed=intake::rule(&self.brief);
                if parsed.is_none() && !self.brief.trim().is_empty(){
                    self.note="I couldn’t split that description into a rule. Fill in the fields above.".into();
                }
                let fields=parsed.unwrap_or_default();
                self.design(fields,false);
                return Ok(())
            }
            Action::Confirm if self.panel==Panel::Design=>{
                if let Some(f)=&self.form {
                    if let Some(i)=f.iter().position(|v|v.trim().is_empty()){
                        self.focus=i;self.caret=usize::MAX;
                        self.note="Fill in the highlighted field to continue.".into();
                    }else if f[1].chars().count()>24 || f[2].chars().count()>32{
                        self.note="Use up to 24 characters for the item type and 32 for the requirement.".into();
                    }else{self.panel=Panel::Confirm}
                }
                return Ok(())
            }
            Action::Edit if self.panel==Panel::Confirm=>{self.panel=Panel::Design;return Ok(())}
            Action::Install if self.panel==Panel::Confirm && self.owner && !tutorial=>{
                if let Some(f)=&self.form{
                    let p=db.create_process(at,[&f[0],&f[1],&f[2],&f[3]])?;
                    self.current=p.key;
                    self.load(db)?;
                    self.note="Workflow saved. Link evidence when you have it.".into();
                }
                return Ok(())
            }
            Action::Entry(id) if self.panel==Panel::Board && self.owner && !tutorial=>{
                self.panel=Panel::Entry(id);
                self.person.clear();self.caret=0;self.select=false;
                return Ok(())
            }
            Action::Link if self.owner && !tutorial=>{
                match &self.panel{
                    Panel::Entry(Some(id))=>{
                        let req=db.proof_draft(at,&self.current,id,&self.person)?;
                        let sim=db.record_simulate(&req)?;
                        self.preview=Some((req,sim));
                        self.panel=Panel::Board;
                    }
                    Panel::Entry(None)=>{
                        db.add_process_item(at,&self.current,&self.person)?;
                        self.load(db)?;
                        self.note="Item saved. The rule now checks it too.".into();
                    }
                    _=>{}
                }
                return Ok(())
            }
            Action::Guide if !tutorial=>{
                self.current.clear();
                self.load(db)?;
                if !self.owner || (self.company.is_none() && self.report["at"]!=0) {
                    self.note="This guide requires an owner and a compatible company workspace.".into();
                    return Ok(())
                }
                self.panel=Panel::Home;
                self.guide=true;
                self.caret=0;
                self.select=false;
                self.agent=medium_store::extra::which_agent();
                return Ok(())
            }
            Action::Extract if self.guide && self.request.is_none()=>{
                if let Some(agent)=&self.agent {
                    match intake::Request::start(agent,&self.brief){
                        Ok(request)=>self.request=Some(request),
                        Err(e)=>self.note=e.into(),
                    }
                }
                return Ok(())
            }
            Action::CancelExtract=>{self.request=None;return Ok(())}
            Action::Switch(area) if self.active(area)=>{
                self.current.clear();self.panel=Panel::Home;
                self.area=area;
                self.page=if self.guide {
                    self.report["watches"][area.key()]["rows"].as_array()
                        .and_then(|rows|rows.iter().position(|r|r["status"]!="covered")).unwrap_or(0)/4
                } else {0};
                self.guide=false;
                return Ok(())
            }
            Action::Pick(area) if self.owner && !tutorial=>{
                self.begin_form(area,Default::default(),false);
                return Ok(())
            }
            Action::Assign=>{
                if let Some((id,at))=&self.assigning {
                    let req=db.work_draft(self.area,id,*at,&self.person)?;
                    let sim=db.record_simulate(&req)?;
                    self.preview=Some((req,sim));
                    self.assigning=None;
                }
                return Ok(())
            }
            Action::New if !tutorial && self.owner=>{
                self.area=Area::Sales;
                self.form=Some(Default::default());
                self.focus=usize::from(self.company.is_some());
                self.caret=0;
                self.select=false;
                return Ok(())
            }
            Action::Focus(i)=>{self.focus=i;self.caret=usize::MAX;self.select=false;return Ok(())}
            Action::Save if !tutorial=>{
                if let Some(f)=&self.form{
                    if let Some(i)=(usize::from(self.company.is_some())..4).find(|&i|f[i].trim().is_empty()) {
                        self.focus=i;
                        self.question=true;
                        self.caret=usize::MAX;
                        self.note="Complete the highlighted field first.".into();
                        return Ok(())
                    }
                    db.save_work(self.report["at"].as_i64().unwrap_or(-1),self.area,[&f[0],&f[1],&f[2],&f[3]])?;
                    self.load(db)?;
                    self.note=match self.area {
                        Area::Projects=>"Project saved. Assign an owner to make responsibility clear.",
                        Area::Invoices=>"Invoice saved. Preview a local reminder to follow up.",
                        Area::Sales if self.workflow["proposal"].is_number()=>"Deal saved. Choose Review next to check the pending follow-up.",
                        Area::Sales=>"Deal saved. Preview a follow-up to plan the next step.",
                    }.into();
                    return Ok(())
                }
            }
            Action::Follow(id,at) if !tutorial=>{
                if self.area==Area::Projects {
                    self.assigning=Some((id,at));self.person.clear();self.caret=0;self.select=false;
                    return Ok(())
                }
                let req=db.work_draft(self.area,&id,at,"")?;
                let sim=db.record_simulate(&req)?;
                self.preview=Some((req,sim));
                self.page=0;
                return Ok(())
            }
            Action::Page(p)=>{self.page=p;return Ok(())}
            Action::Draft(id,at) if tutorial=>{
                let req=db.studio_draft(id,at)?;
                let sim=db.record_simulate(&req)?;
                self.preview=Some((req,sim));
                self.page=0;
                return Ok(())
            }
            Action::Submit=>{
                if let Some((req,_))=self.preview.take() {
                    let result=db.record_write(&req,true)?;
                    self.load(db)?;
                    if let Some(i)=self.pending.iter().position(|p|p["proposal"]==result["proposal"]) {
                        return self.update(db,tutorial,Action::Review(i));
                    }
                }
            }
            Action::Review(i)=>{
                self.form=None;
                self.guide=false;
                let Some(p)=self.pending.get(i) else{return Ok(())};
                let mut text=format!("Requested by {}\n",p["actor"]);
                if let Some(reason)=p["reason"].as_str(){let _=writeln!(text,"Reason  {}",json!(reason));}
                for effect in p["effects"].as_array().into_iter().flatten(){
                    let _=writeln!(text,"\n{} / {}    ·    version {}",effect["type"].as_str().unwrap_or(""),effect["id"].as_str().unwrap_or(""),effect["version"]);
                    if effect["type"]=="task" {
                        if let Some((deal,client))=effect["after"]["deal"].as_str().and_then(|k|self.labels.get(k)){
                            let _=writeln!(text,"Deal  {}   /   Client  {}",json!(deal),json!(client));
                        }
                    }
                    for (key,value) in effect["after"].as_object().into_iter().flatten(){
                        let old=effect["before"].get(key);
                        if old==Some(value) {continue}
                        let _=writeln!(text,"{key}    {}  →  {value}",old.map(|v|v.to_string()).unwrap_or_else(||"new".into()));
                    }
                    for (key,value) in effect["before"].as_object().into_iter().flatten(){
                        if effect["after"].get(key).is_none(){let _=writeln!(text,"{key}    {value}  →  removed");}
                    }
                }
                self.detail=text.lines().flat_map(|line|{
                    let chars:Vec<char>=line.chars().collect();
                    if chars.is_empty(){return vec![String::new()]}
                    let mut rest=chars.as_slice();
                    let mut lines=vec![];
                    while rest.len()>66 {
                        let take=rest[..66].iter().rposition(|c|*c==' ').filter(|i|*i>32).map_or(66,|i|i+1);
                        lines.push(rest[..take].iter().collect());
                        rest=&rest[take..];
                    }
                    lines.push(rest.iter().collect());
                    lines
                }).collect();
                self.page=0;
                self.review=Some(i);
                return Ok(())
            }
            Action::Decide(id,accept)=>{
                if !self.review.and_then(|i|self.pending.get(i)).is_some_and(|p|p["proposal"]==id){return Ok(())}
                let time_entry=self.pending[self.review.unwrap()]["effects"][0]["type"]=="time_entry";
                let export=accept && self.export_receipt && !tutorial;
                let result=if export{db.approve_to_test_folder(id)}else{db.record_decide(id,accept)};
                let delivery=if export && result.as_ref().is_ok_and(|r|r["delivery"].is_object()){
                    Some(db.deliver_test_receipt(id))
                }else{None};
                self.load(db)?;
                if time_entry && self.report["watches"]["scope"].is_object(){self.area=Area::Projects;self.panel=Panel::Hours;}
                if let Some(delivery)=delivery{
                    self.panel=Panel::Receipts;
                    self.note=match delivery{Ok(_)=>"Approved. Your local test receipt was verified.".into(),Err(e)=>e.message};
                    return Ok(())
                }
                self.note=match result {
                    Ok(_) if accept=>"Approved and saved. The evidence has been refreshed.".into(),
                    Ok(_)=>"Rejected. No records changed.".into(),
                    Err(e) if e.code=="stale_evidence"=>"The evidence changed. Nothing was applied. Review the updated records.".into(),
                    Err(e)=>e.message,
                };
                return Ok(())
            }
            _=>{}
        }
        self.load(db)
    }
}

impl App {
    pub(super) fn review_gaps(&mut self,review:GapReview)->Result<(),Reject>{
        let mut d=Desk::default();
        d.load(&self.store)?;
        if !d.owner{return Err(Reject::new("access","Ask a company owner to create this workflow."))}
        d.gaps=Some(review);
        d.caret=usize::MAX;
        self.desk=Some(d);
        Ok(())
    }

    pub(super) fn company_action(&mut self, action:Action) {
        if matches!(action,Action::Insights){self.desk=None;self.company_insights(false);self.redraw();return}
        if matches!(action,Action::Close){self.desk=None;self.redraw();return}
        if matches!(action,Action::Live(_)|Action::FlowTab(_)|Action::FlowPage(_)|Action::FlowStart(_)|Action::FlowBilling(_)|Action::FlowPreview|Action::FlowMatch|Action::FlowMap|Action::FlowColumn(_)|Action::FlowUse|Action::FlowEdit|Action::FlowFocus(_)|Action::FlowApp|Action::FlowSave){
            if let Err(e)=self.flow_action(action){
                if let Some(d)=self.desk.as_mut(){d.note=e.message;}
            }
            self.redraw();
            return
        }
        if let Action::FlowNew(area)=action{
            self.company_action(Action::Open);
            self.company_action(Action::Pick(area));
            return
        }
        if self.desk.as_ref().is_some_and(|d|d.flow.is_some()){self.desk=None;}
        let changed=matches!(action,Action::TrackGaps|Action::Decide(_,true)|Action::EnableHours|Action::Save|Action::Link|Action::Install);
        let desk=self.desk.get_or_insert_with(Desk::default);
        if let Err(e)=desk.perform(&mut self.store,action) {desk.note=e.message;}
        if changed{self.reload_records();}
        self.record_notice=self.store.has_record_reviews();
        self.redraw();
    }

    pub(super) fn company_overlay(&mut self,out:&mut Vec<Cmd>){
        let Some(s)=self.desk.as_ref() else{return};
        let (w,h)=self.size();
        let d=self.dpi().min(w/760.).min(h/520.);
        let x=(w-720.*d)/2.;
        let y=(h-480.*d)/2.;
        let rect=|a:f64,b:f64,c:f64,e:f64|Rect::new(x+a*d,y+b*d,x+(a+c)*d,y+(b+e)*d);
        let (bg,ink,muted,line,good)=if self.light {
            ([250,250,248,255],[6,20,27,255],[69,86,96,255],[221,222,218,255],[15,116,79,255])
        }else{
            ([6,20,27,255],[250,250,248,255],[175,185,189,255],[42,61,71,255],[95,207,166,255])
        };
        // a click outside the dialog closes it
        let mut presses=vec![(Rect::new(0.,0.,w,h),Press::Company(Action::Close)),(rect(0.,0.,720.,480.),Press::Nothing)];
        self.dialog(out,rect(0.,0.,720.,480.),bg,d);
        let label=|out:&mut Vec<Cmd>,a:f64,b:f64,t:&str,size:f64,color:Rgba,width:f64|{
            let short:String=t.chars().take(155).collect();
            self.text(out,&self.fitted(&short,size*d,width*d),Point::new(x+a*d,y+b*d),size*d,color);
        };
        let mut presses_input=vec![];
        let mut button=|out:&mut Vec<Cmd>,a:f64,b:f64,width:f64,title:&str,action:Action,primary:bool|{
            let r=rect(a,b,width,34.);
            if matches!(action,Action::Close) && title=="Close"{
                // closing is a quiet cross in the corner
                let r=Rect::new(r.x1-34.*d,r.y0,r.x1,r.y1);
                if r.contains(self.mouse){out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),Some(Paint::Solid(alpha(ink,0.08))),None));}
                self.icon(out,"x",r.center(),15.*d,alpha(ink,0.7));
                presses.push((r,Press::Company(action)));
                return
            }
            let fill=if primary {alpha(ink,if r.contains(self.mouse){0.86}else{1.})}else{alpha(ink,if r.contains(self.mouse){0.12}else{0.055})};
            out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),Some(Paint::Solid(fill)),None));
            let short:String=title.chars().take(155).collect();
            let fitted=self.fitted(&short,13.*d,(width-20.)*d);
            let tw=self.fonts.width(&fitted,13.*d);
            self.text(out,&fitted,Point::new(r.center().x-tw/2.,r.y0+9.*d),13.*d,if primary{bg}else{ink});
            presses.push((r,Press::Company(action)));
        };
        let sample=s.sample.is_some();
        let mut priority_shown=false;
        let title=if sample{"Northstar Design   /   Practice"}else{s.company.as_deref().unwrap_or("Company records")};
        if s.flow.is_none(){label(out,28.,22.,title,21.,ink,if !sample && !s.receipts.is_empty(){336.}else{430.});}
        // the cross ends where the text and the buttons under it end
        button(out,631.,17.,72.,"Close",Action::Close,false);
        let area=s.area;
        if let Some(f)=&s.flow{
            include!("flow_panel.rs");
        }else if let Some(review)=&s.gaps{
            include!("gap_panel.rs");
        }else if s.panel==Panel::Calendar{
            include!("calendar_panel.rs");
        }else if matches!(s.panel,Panel::Hours|Panel::LogTime(_)|Panel::Receipts){
            include!("scope_panel.rs");
        }else if s.configuring {
            let on=s.workflow["enabled"]==true;
            label(out,28.,74.,"Automatic follow-up drafts",23.,ink,660.);
            label(out,28.,113.,if sample{"Practice only. Your company stays unchanged."}else{"Applies to existing and new open sales deals in this company."},15.,muted,660.);
            for (i,(heading,detail)) in [
                ("1    Check open deals","After each record change, check for deals without an open task."),
                ("2    Prepare one task","Skip uncertain matches. Leave the next draft in the review queue."),
                ("3    Wait for your decision","Approval creates a local task. Kitsune never contacts the client.")
            ].into_iter().enumerate(){
                let y=160.+i as f64*64.;
                label(out,28.,y,heading,16.,ink,660.);
                label(out,58.,y+24.,detail,14.,muted,630.);
            }
            label(out,28.,352.,if on{"Pausing withdraws any pending automatic draft. Approved tasks stay."}
                else{"Rejecting a draft skips that deal until its record changes."},14.,muted,660.);
            button(out,28.,419.,98.,"Back",Action::Back,false);
            if sample {button(out,143.,419.,274.,"Try in a fresh practice copy",Action::FreshAutomation,false);}
            button(out,448.,419.,244.,if on{"Pause automatic drafts"}else{"Enable automatic drafts"},Action::SetAutomation(!on),true);
        }else if s.guide {
            label(out,28.,66.,"What would you like to organize?",21.,ink,664.);
            let context=if !s.pending.is_empty() {
                "You have changes waiting for review. Check those before starting new work.".to_string()
            } else if let Some(p)=s.priority(){
                let row=s.report["watches"][&p.key]["rows"].as_array().unwrap().iter().find(|r|r["status"]=="missing").unwrap();
                format!("{}   /   {} needs {}.",p.subject,row["fields"]["title"].as_str().unwrap_or("Item"),p.requirement)
            } else if let Some(a)=s.recommendation(){
                let row=s.report["watches"][a.key()]["rows"].as_array().unwrap().iter().find(|r|r["status"]!="covered").unwrap();
                let title=row["fields"]["title"].as_str().unwrap_or("Untitled");
                let reason=match a {
                    Area::Projects=>"needs an owner", Area::Invoices=>"needs a reminder",
                    Area::Sales if row["status"]=="ambiguous"=>"needs a link checked",
                    Area::Sales=>"needs a follow-up",
                };
                format!("{}   /   {title} {reason}.",a.label())
            }else if s.flows.iter().any(|p|!s.report["watches"][&p.key]["rows"].is_array())
                || Area::ALL.into_iter().any(|a|s.active(a) && !s.report["watches"][a.key()]["rows"].is_array()){
                "Some checks are unavailable. Open Company to review the rules.".to_string()
            }else if s.company.is_some(){
                "Your current checks are clear. Add another workflow when you need one.".to_string()
            }else if s.agent.is_none(){
                "Type a rule and choose Custom workflow, or pick an option below.".to_string()
            }else{
                "Describe your work or type a rule and choose Custom workflow.".to_string()
            };
            label(out,28.,105.,&context,14.,muted,666.);
            let r=rect(28.,139.,664.,116.);
            out.push(shape(RoundedRect::from_rect(r,9.*d).to_path(0.1),Some(Paint::Solid(bg)),Some((Paint::Solid(good),d))));
            let mut value=s.brief.clone();
            let empty=value.is_empty();
            if empty {value="Try “Every shipment needs a signed receipt” or describe a deal, project or invoice.".into();}
            else {
                let end=value.char_indices().nth(s.caret).map_or(value.len(),|(b,_)|b);
                value.insert(end,'|');
            }
            let wrapped=self.fonts.wrap_as(&value,14.*d,Face::SANS,628.*d,true);
            for (i,line) in wrapped.lines().take(5).enumerate(){label(out,42.,151.+i as f64*19.,line,14.,if empty{muted}else{ink},635.);}
            if s.request.is_some(){
                label(out,28.,275.,"Reading your description…",14.,muted,465.);
                button(out,552.,265.,140.,"Stop",Action::CancelExtract,false);
            }else{
                let request=s.brief.to_lowercase();
                if s.active(Area::Projects) && (request.contains("track hours") || request.contains("project hours") || request.contains("over budget") || request.contains("log time")){
                    label(out,28.,275.,"Check approved time against the project agreement.",13.,muted,461.);
                    button(out,495.,265.,197.,"Open project hours",Action::Hours,true);
                }else if let Some(agent)=&s.agent {
                    label(out,28.,275.,"Sends the description above to your selected AI agent.",13.,muted,464.);
                    button(out,495.,265.,197.,&format!("Analyze with {}",if agent=="claude"{"Claude"}else{"Codex"}),Action::Extract,true);
                }else{
                    label(out,28.,275.,"Offline mode    ·    Use “Every … needs …” to draft a rule on this Mac.",13.,muted,663.);
                }
                label(out,28.,316.,if s.agent.is_some(){"Or enter details yourself"}else{"Start here"},13.,muted,650.);
                for (j,a) in Area::ALL.iter().enumerate(){
                    let text=format!("Add {}",a.kind());
                    button(out,28.+j as f64*166.,339.,154.,&text,Action::Pick(*a),false);
                }
                button(out,526.,339.,166.,"Custom workflow",Action::Custom,intake::rule(&s.brief).is_some());
                if !s.flows.is_empty(){button(out,128.,419.,160.,"My workflows",Action::Directory,false);}
                button(out,28.,419.,86.,"Back",Action::Back,false);
                if !s.pending.is_empty(){
                    button(out,474.,419.,218.,"Review pending changes",Action::Review(0),true);
                }else if let Some(p)=s.priority(){
                    button(out,474.,419.,218.,"Review missing proof",Action::Board(p.key.clone()),true);
                }else if let Some(a)=s.recommendation(){
                    button(out,474.,419.,218.,&format!("Review {}  →",a.label()),Action::Switch(a),true);
                }
            }
        }else if let Some((id,_))=&s.assigning {
            let row=s.report["watches"][area.key()]["rows"].as_array().and_then(|rows|rows.iter().find(|r|r["id"]==*id));
            label(out,28.,88.,"Who is responsible for this project?",20.,ink,653.);
            if let Some(row)=row {
                label(out,28.,135.,&format!("{}   /   {}",row["fields"]["title"].as_str().unwrap_or(""),row["fields"]["client"].as_str().unwrap_or("")),15.,muted,660.);
            }
            let r=rect(28.,182.,664.,48.);
            out.push(shape(RoundedRect::from_rect(r,8.*d).to_path(0.1),Some(Paint::Solid(bg)),Some((Paint::Solid(good),d))));
            label(out,42.,196.,&format!("{}|",s.person),16.,ink,630.);
            label(out,28.,256.,"This records responsibility locally. It does not invite anyone or grant access.",14.,muted,658.);
            button(out,28.,419.,88.,"Cancel",Action::Back,false);
            button(out,493.,419.,199.,"Preview assignment",Action::Assign,true);
        }else if let Panel::Entry(id)=&s.panel {
            if let Some(p)=s.flows.iter().find(|p|p.key==s.current){
                let row=s.report["watches"][&p.key]["rows"].as_array().and_then(|rows|rows.iter().find(|r|r["id"].as_str()==id.as_deref()));
                let question=if id.is_some(){format!("Link evidence for {}",row.and_then(|r|r["fields"]["title"].as_str()).unwrap_or("this item"))}
                    else{format!("Add another {}",p.subject)};
                label(out,28.,78.,&question,20.,ink,660.);
                label(out,28.,125.,&p.sentence(),15.,muted,660.);
                if let Some(item)=id{
                    if s.report["watches"][&p.key]["rows"].as_array().is_some_and(|rows|rows.iter().any(|other|
                        other["id"]!=*item && row.is_some_and(|r|r["fields"]["title"]==other["fields"]["title"]))){
                        label(out,28.,151.,item,12.,muted,650.);
                    }
                }
                label(out,28.,181.,if id.is_some(){"Evidence reference or note"}else{"Name or reference number"},14.,ink,650.);
                let r=rect(28.,211.,664.,48.);
                out.push(shape(RoundedRect::from_rect(r,8.*d).to_path(0.1),Some(Paint::Solid(bg)),Some((Paint::Solid(good),d))));
                let mut value=s.person.clone();
                let end=value.char_indices().nth(s.caret).map_or(value.len(),|(b,_)|b);
                value.insert(end,'|');
                label(out,42.,226.,&value,15.,ink,630.);
                label(out,28.,280.,if id.is_some(){"You verify the evidence. Kitsune stores your reference locally after approval."}
                    else{"This item starts with no evidence. You can link it later."},14.,muted,660.);
                button(out,28.,419.,90.,"Cancel",Action::Back,false);
                button(out,508.,419.,184.,if id.is_some(){"Preview link"}else{"Save item"},Action::Link,true);
            }
        }else if s.panel==Panel::Confirm {
            if let Some(f)=&s.form {
                label(out,28.,76.,"Review your workflow",21.,ink,664.);
                label(out,28.,119.,&format!("Each {} needs {}.",f[1],f[2]),17.,ink,664.);
                for (i,(name,value)) in [("Company",&f[0]),("Track",&f[1]),("Required evidence",&f[2]),("First item",&f[3])].iter().enumerate(){
                    let yy=170.+i as f64*32.;
                    label(out,28.,yy,name,14.,muted,190.);
                    label(out,231.,yy,value,15.,ink,460.);
                }
                label(out,28.,322.,"Kitsune will flag each new item until you approve a reference linked to it.",14.,muted,660.);
                label(out,28.,347.,"This creates a local list and a permanent rule. No messages will be sent.",14.,muted,660.);
                button(out,28.,419.,120.,"Edit details",Action::Edit,false);
                button(out,508.,419.,184.,"Create workflow",Action::Install,true);
            }
        }else if let Some(f)=&s.form {
            let custom=s.panel==Panel::Design;
            let names=if custom {["Company name","What do you track?","What does each need?","First item name or ID"]}else{match area {
                Area::Sales=>["Company name","Client name","Deal name","Value in USD (whole dollars)"],
                Area::Projects=>["Company name","Client name","Project name","Planned hours (whole hours)"],
                Area::Invoices=>["Company name","Client name","Invoice number","Unpaid USD (whole dollars)"],
            }};
            let missing=(usize::from(s.company.is_some())..4).find(|&i|f[i].trim().is_empty());
            let prefix=if s.extracted {"AI draft"}else{area.label()};
            let heading=if custom {if s.extracted{"Check the rule suggested by AI"}else{"Define a rule for your work"}.to_string()}else if let Some(i)=missing.filter(|_|s.question){let question=match (i,area){
                    (0,_)=>"What’s your company called?", (1,_)=>"Who is the client?",
                    (2,Area::Projects)=>"What’s the project called?", (2,Area::Sales)=>"What’s the deal called?",
                    (2,_)=>"What’s the invoice number?", (_,Area::Projects)=>"How many hours are planned?",
                    (_,Area::Sales)=>"How much is the deal worth?", _=>"How much is still unpaid?",
                };
                format!("{prefix}   /   {question}")}
                else{format!("{prefix}   /   Check your details before saving")};
            label(out,28.,68.,&heading,16.,ink,650.);
            for (i,name) in names.iter().enumerate(){
                if i==0 && s.company.is_some(){continue}
                // a company already named needs no row of its own
                let top=111.+(i-usize::from(s.company.is_some())) as f64*52.;
                label(out,28.,top+9.,name,14.,muted,241.);
                let r=rect(273.,top,419.,38.);
                out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),Some(Paint::Solid(bg)),
                    Some((Paint::Solid(if s.focus==i{good}else{line}),d))));
                let mut value=f[i].clone();
                if i==s.focus {
                    let end=value.char_indices().nth(s.caret).map_or(value.len(),|(b,_)|b);
                    value.insert(end,'|');
                }
                label(out,284.,top+10.,&value,14.,ink,392.);
                presses_input.push((r,Press::Company(Action::Focus(i))));
            }
            label(out,28.,337.,if custom && !s.brief.is_empty(){&s.brief}else if custom{"Example    ·    shipment    /    a signed receipt    /    SH-104"}else{area.reason()},13.,muted,660.);
            button(out,28.,419.,90.,"Cancel",Action::Back,false);
            if custom {button(out,508.,419.,184.,"Review workflow",Action::Confirm,true);}
            else {button(out,508.,419.,184.,&format!("Save {}",area.kind()),Action::Save,true);}
        }else if let Some(p)=s.review.and_then(|i|s.pending.get(i)){
            label(out,28.,69.,&format!("Review proposal #{}    ·    All changes apply together",p["proposal"]),16.,ink,660.);
            let pages=s.detail.len().div_ceil(13).max(1);
            for (j,t) in s.detail.iter().skip(s.page*13).take(13).enumerate(){
                self.mono(out,t,Point::new(x+28.*d,y+(107.+j as f64*21.)*d),13.*d,ink);
            }
            let id=p["proposal"].as_i64().unwrap();
            button(out,28.,419.,78.,"Back",Action::Back,false);
            if s.page>0{button(out,118.,419.,95.,"Previous",Action::Page(s.page-1),false);}
            if !sample && s.page+1==pages{
                button(out,222.,419.,218.,if s.export_receipt{"✓  Save local test receipt"}else{"Save local test receipt"},Action::ToggleReceipt,s.export_receipt);
                label(out,28.,385.,"Optional receipt includes record IDs and versions only. Nothing is sent.",13.,muted,660.);
            }else{label(out,244.,428.,&format!("{} / {pages}",s.page+1),13.,muted,125.);}
            button(out,452.,419.,90.,"Reject",Action::Decide(id,false),false);
            if s.page+1<pages {button(out,554.,419.,138.,"Next page",Action::Page(s.page+1),true);}
            else{button(out,554.,419.,138.,"Approve",Action::Decide(id,true),true);}
        }else if let Some((req,sim))=s.preview.as_ref().filter(|(req,_)|req["ops"][0]["type"]=="time_entry"){
            let fields=&req["ops"][0]["fields"];
            let row=sim["after"]["scope"]["rows"].as_array().unwrap().iter().find(|r|r["id"]==fields["project"]).unwrap();
            let total=row["total"].as_f64().unwrap();
            let remaining=row["remaining"].as_f64().unwrap();
            let hours=fields["hours"].as_f64().unwrap();
            label(out,28.,77.,"Preview time entry",22.,ink,660.);
            label(out,28.,124.,&format!("{}  /  {}",row["fields"]["client"].as_str().unwrap_or(""),row["fields"]["title"].as_str().unwrap_or("")),17.,ink,660.);
            label(out,28.,186.,&format!("{} h logged  +  {hours} h new  =  {total} h",total-hours),21.,ink,660.);
            let detail=if remaining<0.{format!("{} h over the agreed {} h",-remaining,total+remaining)}
                else{format!("{remaining} h left of the agreed {} h",total+remaining)};
            label(out,28.,231.,&detail,16.,if remaining<0.{ink}else{good},660.);
            label(out,28.,295.,"Approval records time only. Billing and the agreed hours stay unchanged.",14.,muted,662.);
            button(out,28.,419.,90.,"Cancel",Action::Back,false);
            button(out,494.,419.,198.,"Review time entry",Action::Submit,true);
        }else if let Some((req,sim))=&s.preview {
            label(out,28.,77.,"Simulation   /   Nothing has been saved",18.,ink,660.);
            label(out,28.,122.,req["reason"].as_str().unwrap_or(""),14.,muted,660.);
            let area=if sample{Area::Sales}else{area};
            if let Some(name)=req["ops"][0]["fields"]["owner"].as_str(){
                label(out,28.,228.,&format!("Proposed owner   /   {name}"),16.,ink,656.);
            }
            let (key,field)=if s.current.is_empty(){(area.key(),area.kind())}else{
                label(out,28.,228.,&format!("Evidence   /   {}",req["ops"][0]["fields"]["reference"].as_str().unwrap_or("")),15.,ink,656.);
                (s.current.as_str(),"item")
            };
            let before=&sim["before"][key]["rows"];
            for (j,row) in sim["after"][key]["rows"].as_array().into_iter().flatten().enumerate(){
                if row["id"]!=req["ops"][0]["fields"][field]{continue}
                let yy=178.;
                label(out,28.,yy,row["fields"]["title"].as_str().unwrap_or(""),16.,ink,210.);
                label(out,254.,yy,before[j]["status"].as_str().unwrap_or(""),15.,muted,146.);
                label(out,416.,yy,"→",16.,muted,38.);
                label(out,490.,yy,row["status"].as_str().unwrap_or(""),15.,good,150.);
            }
            button(out,28.,419.,90.,"Cancel",Action::Back,false);
            button(out,504.,419.,188.,"Review exact changes",Action::Submit,true);
        }else{
            let watches=&s.report["watches"];
            if s.panel==Panel::Directory || s.panel==Panel::Board {
                button(out,28.,64.,137.,"Workflows",Action::Directory,s.panel==Panel::Directory);
                let mut tab=175.;
                for a in Area::ALL {
                    if s.active(a){button(out,tab,64.,102.,a.label(),Action::Switch(a),false);tab+=112.;}
                }
                if s.owner {button(out,522.,64.,170.,"Guide me  →",Action::Guide,false);}
                let count;
                if s.panel==Panel::Directory {
                    count=s.flows.len();
                    label(out,28.,118.,"Your rules   /   Open a workflow to see its items and evidence.",14.,muted,664.);
                    for (i,p) in s.flows.iter().skip(s.page*4).take(4).enumerate(){
                        let yy=152.+i as f64*44.;
                        let text=watches[&p.key]["rows"].as_array().map(|rows|format!("{} missing",rows.iter().filter(|r|r["status"]=="missing").count())).unwrap_or("Unavailable".into());
                        label(out,28.,yy,&p.sentence(),14.,ink,486.);
                        button(out,534.,yy-7.,158.,&format!("{text}   →"),Action::Board(p.key.clone()),false);
                    }
                    if s.owner {button(out,28.,332.,168.,"New workflow",Action::Custom,false);}
                } else if let Some(p)=s.flows.iter().find(|p|p.key==s.current) {
                    let rows=watches[&p.key]["rows"].as_array();
                    count=rows.map_or(0,Vec::len);
                    label(out,28.,116.,&p.sentence(),16.,ink,502.);
                    if rows.is_some(){
                        let n=missing(&s.report,p);
                        let status=if n==0{"All linked".to_string()}else{format!("{n} of {count} missing")};
                        label(out,539.,117.,&status,14.,if n==0{good}else{ink},152.);
                    }
                    if rows.is_none(){label(out,28.,160.,"Results unavailable. Check rule limits.",14.,muted,660.);}
                    for (i,r) in rows.into_iter().flatten().skip(s.page*4).take(4).enumerate(){
                        let yy=155.+i as f64*43.;
                        let id=r["id"].as_str().unwrap_or("");
                        label(out,28.,yy,r["fields"]["title"].as_str().unwrap_or(""),15.,ink,214.);
                        if rows.is_some_and(|all|all.iter().any(|other|other["id"]!=r["id"] && other["fields"]["title"]==r["fields"]["title"])){
                            label(out,28.,yy+18.,id,11.,muted,218.);
                        }
                        if r["status"]=="covered" {
                            label(out,261.,yy,"Linked",14.,good,112.);
                            let proof=r["evidence"]["confirmed"][0].as_str().and_then(|id|s.references.get(id)).map(String::as_str).unwrap_or("See record");
                            label(out,370.,yy,proof,14.,ink,316.);
                        } else {
                            label(out,261.,yy,"Missing evidence",14.,muted,185.);
                            if s.owner && s.pending.is_empty(){button(out,527.,yy-5.,165.,"Link evidence",Action::Entry(Some(id.into())),true);}
                        }
                    }
                    if s.owner && rows.is_some(){button(out,28.,332.,198.,"Add another item",Action::Entry(None),false);}
                } else {count=0;}
                if s.page>0 {button(out,454.,332.,112.,"Previous",Action::Page(s.page-1),false);}
                if (s.page+1)*4<count {button(out,580.,332.,112.,"Next",Action::Page(s.page+1),false);}
            } else if sample {
                label(out,28.,72.,"Which deals still need a next step?",18.,ink,660.);
                label(out,28.,105.,"Only a task naming the deal counts. Morgan has two deals and one unlinked call.",14.,muted,666.);
                for (j,row) in watches["follow_up"]["rows"].as_array().into_iter().flatten().take(3).enumerate(){
                    let yy=151.+j as f64*56.;
                    let status=row["status"].as_str().unwrap_or("unknown");
                    let title=row["fields"]["title"].as_str().unwrap_or("");
                    label(out,28.,yy,&format!("{title}    ·    {}",if j==0{"Alex"}else{"Morgan"}),15.,ink,205.);
                    label(out,245.,yy,match status{"missing"=>"Needs task","ambiguous"=>"Check link","covered"=>"Covered",_=>status},14.,if status=="covered"{good}else{muted},119.);
                    let evidence=&row["evidence"];
                    let proof=match evidence["confirmed"][0].as_str().or_else(||evidence["hints"][0].as_str()){
                        Some("T2")=>"Discovery call", Some("T3")=>"Hosting plan",
                        Some(_)=>"Follow-up",None=>"No task"
                    };
                    label(out,365.,yy,proof,13.,muted,133.);
                    if status=="covered" && s.owner{
                        button(out,504.,yy-8.,188.,"Plan in Calendar",Action::Schedule(row["id"].as_str().unwrap().into(),0),false);
                    }
                    if s.pending.is_empty(){
                        let at=s.report["at"].as_i64().unwrap();
                        if row["id"]=="D1" && status=="missing"{button(out,504.,yy-8.,188.,"Preview follow-up",Action::Draft("D1",at),true);}
                        if row["id"]=="D2" && status=="ambiguous"{button(out,504.,yy-8.,188.,"Link call to Website?",Action::Draft("D2",at),false);}
                    }
                }
                button(out,28.,323.,211.,if s.workflow["enabled"]==true{"Automatic drafts  ·  On"}else{"Automate follow-ups"},Action::Automation,false);
                button(out,252.,323.,204.,"Try project hours",Action::PracticeHours,false);
                label(out,473.,332.,"Practice data only",13.,muted,215.);
            }else if s.company.is_some() && watches[area.key()]["rows"].is_array() {
                let rows=watches[area.key()]["rows"].as_array().unwrap();
                let mut tab=28.;
                for a in Area::ALL {
                    if !s.active(a) {continue}
                    let text=format!("{}  ·  {}",a.label(),s.outstanding(a));
                    button(out,tab,66.,137.,&text,Action::Switch(a),a==area);
                    tab+=147.;
                }
                if s.owner {button(out,524.,66.,168.,"Guide me  →",Action::Guide,false);}
                label(out,28.,112.,area.reason(),13.,muted,662.);
                for (i,row) in rows.iter().skip(s.page*4).take(4).enumerate(){
                    let yy=143.+i as f64*46.;
                    label(out,28.,yy,row["fields"]["title"].as_str().unwrap_or(""),15.,ink,203.);
                    let client=row["fields"]["client"].as_str().or_else(||row["id"].as_str().and_then(|id|s.labels.get(id)).map(|pair|pair.1.as_str())).unwrap_or("");
                    label(out,28.,yy+19.,client,12.,muted,204.);
                    let quantity=if area==Area::Projects{format!("{} hours",row["fields"]["hours"])}
                        else{format!("$ {:.2}",row["fields"]["cents"].as_f64().unwrap_or(0.)/100.)};
                    label(out,244.,yy,&quantity,14.,ink,124.);
                    let status=row["status"].as_str().unwrap_or("");
                    let word=match (area,status) {
                        (Area::Projects,"missing")=>"Unassigned", (Area::Projects,"covered")=>"Assigned",
                        (Area::Invoices,"missing")=>"No reminder", (Area::Invoices,"covered")=>"Reminder set",
                        (_,"missing")=>"Needs task", (_,"ambiguous")=>"Check link", _=>"Covered",
                    };
                    label(out,374.,yy,word,14.,if status=="covered"{good}else{muted},119.);
                    if area==Area::Sales && status=="covered" && s.owner{
                        button(out,502.,yy-6.,190.,"Plan in Calendar",Action::Schedule(row["id"].as_str().unwrap().into(),0),false);
                    }
                    if area==Area::Projects && status=="covered" {
                        if let Some(name)=row["evidence"]["confirmed"][0].as_str().and_then(|id|s.owners.get(id)) {
                            label(out,498.,yy,name,14.,ink,190.);
                        }
                    }
                    if status=="missing" && s.pending.is_empty() && s.owner {
                        let t=match area {Area::Projects=>"Assign owner",Area::Invoices=>"Preview reminder",Area::Sales=>"Preview follow-up"};
                        button(out,502.,yy-6.,190.,t,Action::Follow(row["id"].as_str().unwrap().into(),s.report["at"].as_i64().unwrap()),true);
                    }
                }
                if s.owner {button(out,28.,328.,189.,&format!("Add {}",area.kind()),Action::Pick(area),false);}
                if area==Area::Projects{
                    let count=s.report["watches"]["scope"]["rows"].as_array().map_or(0,|v|v.iter().filter(|r|r["status"]=="over").count());
                    let title=if count==0{"Track project hours".into()}else{format!("Project hours · {count} over")};
                    button(out,227.,328.,218.,&title,Action::Hours,count>0);
                }
                if area==Area::Sales && s.owner {
                    button(out,227.,328.,218.,if s.workflow["enabled"]==true{"Automatic drafts  ·  On"}else{"Automate follow-ups"},Action::Automation,false);
                }
                if s.page>0 {button(out,455.,328.,102.,"Previous",Action::Page(s.page-1),false);}
                if (s.page+1)*4<rows.len(){button(out,577.,328.,115.,"Next",Action::Page(s.page+1),false);}
            }else{
                if s.report["at"]==0 && s.owner {
                    button(out,28.,152.,232.,"Add my first client and deal",Action::New,false);
                    button(out,272.,152.,175.,"Guide me  →",Action::Guide,true);
                }
                label(out,28.,78.,"Review proposed changes before they reach your company.",17.,ink,665.);
                let defs=watches.as_object();
                if defs.is_none_or(|m|m.is_empty()){
                    label(out,28.,112.,"No rules yet. Try a sample company to see how evidence and approvals work.",14.,muted,662.);
                }
                for (j,(name,r)) in defs.into_iter().flat_map(|m|m.iter()).take(4).enumerate(){
                    let yy=128.+j as f64*54.;
                    let counts=if let Some(rows)=r["rows"].as_array(){
                        format!("{} of {} need attention",rows.iter().filter(|v|v["status"]!="covered").count(),rows.len())
                    }else{"Check rule limits".into()};
                    label(out,28.,yy,&format!("{name}    ·    {counts}"),15.,ink,660.);
                    label(out,28.,yy+22.,r["rule"]["reason"].as_str().unwrap_or(""),13.,muted,660.);
                }
            }
            if !sample && !s.receipts.is_empty(){
                button(out,376.,17.,132.,"Test receipts",Action::Receipts,false);
            }
            if !sample && s.panel==Panel::Home && s.note.is_empty()
                && s.workflow["issue"].as_str().unwrap_or("").is_empty() {
                if let Some(headline)=self.company_priority["headline"].as_str(){
                    let client=self.company_priority["client"].as_str().unwrap_or("");
                    label(out,28.,376.,&format!("{headline} · {client}"),14.,ink,505.);
                    button(out,540.,369.,152.,"Review work  →",Action::Live("priority"),false);
                    priority_shown=true;
                }
            }
            if !sample {button(out,516.,17.,145.,"Live work  →",Action::Live("board"),false);}
            else{button(out,466.,17.,195.,"Try deal to payment  →",Action::Live("practice"),false);}
            button(out,28.,419.,168.,if sample{"My company"}else{"Try sample company"},if sample{Action::Open}else{Action::Sample},false);
            button(out,208.,419.,93.,"Refresh",Action::Refresh,false);
            if !s.flows.is_empty() && s.panel==Panel::Home {
                button(out,312.,419.,141.,"Workflows",Action::Directory,false);
            }
            if !s.pending.is_empty(){
                button(out,468.,419.,224.,&format!("Review next   ·   {} pending",s.pending.len()),Action::Review(0),true);
            }else if !sample && self.record_notice {
                button(out,475.,419.,217.,"New changes · Refresh",Action::Refresh,true);
            }else if !sample{button(out,468.,419.,224.,"Understand my company",Action::Insights,true);}
            else{label(out,494.,426.,"No pending changes",14.,muted,200.);}
        }
        let note=if s.note.is_empty() && !s.configuring && s.review.is_none(){
            s.workflow["issue"].as_str().unwrap_or("")
        }else{&s.note};
        if !priority_shown{label(out,28.,380.,note,13.,muted,662.);}
        presses.extend(presses_input);
        self.presses=presses;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_can_start_preview_then_reject_and_approve() {
        let mut db=Store::memory(None).unwrap();
        let mut desk=Desk::default();
        desk.perform(&mut db,Action::Open).unwrap();
        desk.perform(&mut db,Action::New).unwrap();
        desk.form=Some(["Studio".into(),"Alex".into(),"Website".into(),"1250".into()]);
        desk.perform(&mut db,Action::Save).unwrap();
        assert_eq!(desk.company.as_deref(),Some("Studio"));
        assert_eq!(desk.labels.values().next().unwrap().1,"Alex");
        let id=desk.report["watches"]["follow_up"]["rows"][0]["id"].as_str().unwrap().to_owned();
        for (proposal,accept) in [(1,false),(2,true)] {
            desk.perform(&mut db,Action::Follow(id.clone(),1)).unwrap();
            assert!(desk.preview.is_some());
            assert_eq!(db.record_watch().unwrap()["at"],1);
            desk.perform(&mut db,Action::Submit).unwrap();
            assert!(desk.review.is_some());
            assert!(db.has_record_reviews());
            assert!(desk.detail.iter().any(|line|line.contains("Follow up on Website")));
            desk.perform(&mut db,Action::Decide(proposal,accept)).unwrap();
            assert!(!db.has_record_reviews());
            assert_eq!(desk.report["watches"]["follow_up"]["rows"][0]["status"], if accept{"covered"}else{"missing"});
        }
    }
}

#[cfg(test)]
#[test]
fn walkthrough_uses_the_actual_desktop_controls() {
    // Run in a child with a private home so no test can open the user's database.
    if std::env::var_os("KIT_WALK_CHILD").is_none() {
        let dir=std::env::temp_dir().join(format!("kitsune-walk-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        let status=std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","company::walkthrough_uses_the_actual_desktop_controls","--nocapture"])
            .env("KIT_WALK_CHILD","yes").env("MEDIUM_HOME",&dir).env("MEDIUM_DB",dir.join("world.db"))
            .env("MEDIUM_SEED",concat!(env!("CARGO_MANIFEST_DIR"),"/../../worlds/initial.json"))
            .env_remove("MEDIUM_VIEW_ASK").env_remove("MEDIUM_VIEW_JOB").env_remove("MEDIUM_VIEW_FILE").env_remove("MEDIUM_VIEW_ONBOARD")
            .status().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(status.success());
        return
    }
    let mut app=App::new("origin".into()).unwrap();
    app.check_startup();
    build_status::walkthrough(&mut app);
    password::walkthrough(&mut app);
    starters::walkthrough(&mut app);
    app.press("sample".into());
    let frame=|app:&mut App, name:&str, expected:fn(&Action)->bool|{
        let mut cmds=vec![];
        app.company_overlay(&mut cmds);
        if let Some(dir)=std::env::var_os("KIT_RENDER_DIR") {
            let png=medium_render::cpu::png(&cmds,Rect::new(258.,138.,1022.,662.),916,[250,250,248,255]);
            std::fs::write(PathBuf::from(dir).join(format!("{name}.png")),png).unwrap();
        }
        // The full-window dismiss region is behind the dialog. Click the visible control.
        let at=app.presses.iter().find_map(|(r,p)|match p{
            Press::Company(Action::Close) if r.width()>=app.size().0=>None,
            Press::Company(a) if expected(a)=>Some(r.center()),
            _=>None
        }).expect(name);
        app.click(at,false);
    };
    frame(&mut app,"practice-start",|a|matches!(a,Action::Live("practice")));
    frame(&mut app,"practice-deal",|a|matches!(a,Action::FlowStart(0)));
    frame(&mut app,"practice-owner",|a|matches!(a,Action::FlowPreview));
    frame(&mut app,"practice-confirm",|a|matches!(a,Action::FlowSave));
    frame(&mut app,"practice-assigned",|a|matches!(a,Action::FlowStart(0)));
    frame(&mut app,"practice-delivered",|a|matches!(a,Action::FlowPreview));
    frame(&mut app,"practice-bill",|a|matches!(a,Action::FlowSave));
    frame(&mut app,"practice-unpaid",|a|matches!(a,Action::FlowTab("checks")));
    let checks=app.desk.as_ref().unwrap().flow.as_ref().unwrap();
    assert_eq!(checks.board["checks"][0]["code"],"open_balance");
    assert_eq!(checks.board["delivered_open_cents"],280000);
    app.desk.as_mut().unwrap().flow.as_mut().unwrap().board["at"]=json!(-1);
    app.company_action(Action::FlowStart(0));
    assert_eq!(app.desk.as_ref().unwrap().flow.as_ref().unwrap().tab,"checks");
    assert!(app.desk.as_ref().unwrap().note.contains("Records changed"));
    app.company_action(Action::FlowTab("checks"));
    frame(&mut app,"follow-up-review",|a|matches!(a,Action::FlowBilling(0)));
    frame(&mut app,"follow-up-preview",|a|matches!(a,Action::FlowTab("checks")));
    assert_eq!(app.desk.as_ref().unwrap().flow.as_ref().unwrap().board["checks"][0]["billing_step"],"follow_up");
    frame(&mut app,"follow-up-retry",|a|matches!(a,Action::FlowBilling(0)));
    frame(&mut app,"follow-up-save",|a|matches!(a,Action::FlowSave));
    let saved=&app.desk.as_ref().unwrap().flow.as_ref().unwrap().board;
    assert!(saved["checks"][0]["billing_step"].is_null());
    assert_eq!(saved["delivered_open_cents"],280000);
    frame(&mut app,"linked-review",|a|matches!(a,Action::FlowStart(0)));
    let focused=app.desk.as_ref().unwrap().flow.as_ref().unwrap();
    assert_eq!(focused.tab,"invoices");
    assert_eq!(focused.board["invoices"][0]["title"],"INV-108");
    assert!(focused.plan.is_none());
    frame(&mut app,"linked-invoice",|a|matches!(a,Action::FlowStart(0)));
    frame(&mut app,"practice-collect",|a|matches!(a,Action::FlowSave));
    assert_eq!(app.desk.as_ref().unwrap().flow.as_ref().unwrap().board["checks"],json!([]));
    frame(&mut app,"practice-done",|a|matches!(a,Action::FlowTab("sales")));
    assert_eq!(app.desk.as_ref().unwrap().flow.as_ref().unwrap().board["sales"][0]["detail"],"INV-108 · Paid");
    let sample=app.desk.as_mut().unwrap().sample.as_mut().unwrap();
    let import=sample.live_plan(&json!({"at":sample.record_cursor().unwrap(),"step":"sales",
        "rows":[{"client":"June Studio","title":"Launch support","usd":1500,"stage":2}]})).unwrap();
    sample.record_write(&import["request"],false).unwrap();
    let at=sample.record_cursor().unwrap();
    app.company_action(Action::FlowTab("sales"));
    frame(&mut app,"assignment-sales",|a|matches!(a,Action::FlowTab("checks")));
    frame(&mut app,"assignment-review",|a|matches!(a,Action::FlowStart(0)));
    let form=app.desk.as_mut().unwrap().flow.as_mut().unwrap();
    assert_eq!(form.step,"win");
    form.fields[0].2="Morgan".into();
    form.fields[1].2="12".into();
    frame(&mut app,"assignment-form",|a|matches!(a,Action::FlowPreview));
    frame(&mut app,"assignment-preview",|a|matches!(a,Action::FlowEdit));
    assert_eq!(app.desk.as_ref().unwrap().sample.as_ref().unwrap().record_cursor().unwrap(),at);
    frame(&mut app,"assignment-edit",|a|matches!(a,Action::FlowPreview));
    frame(&mut app,"assignment-save",|a|matches!(a,Action::FlowSave));
    let refreshed=app.desk.as_ref().unwrap().flow.as_ref().unwrap();
    assert_eq!(refreshed.tab,"checks");
    assert_eq!(refreshed.board["checks"],json!([]));
    app.company_action(Action::FlowTab("sales"));
    frame(&mut app,"practice-result",|a|matches!(a,Action::Close));
    assert_eq!(app.store.live_board().unwrap()["at"],0);
    app.press("sample".into());
    frame(&mut app,"calendar-start",|a|matches!(a,Action::Schedule(id,0) if id=="D3"));
    frame(&mut app,"calendar-date",|a|matches!(a,Action::Date(true)));
    frame(&mut app,"calendar-preview",|a|matches!(a,Action::SaveCalendar));
    frame(&mut app,"calendar-saved",|a|matches!(a,Action::OpenCalendar));
    frame(&mut app,"calendar-import",|a|matches!(a,Action::Back));
    assert_eq!(std::fs::read_dir(db_path().with_file_name("Practice calendar")).unwrap().count(),1);
    assert_eq!(app.store.record_cursor().unwrap(),0);
    frame(&mut app,"hours-start",|a|matches!(a,Action::PracticeHours));
    frame(&mut app,"hours-demo",|a|matches!(a,Action::LogTime(_)));
    app.key_pressed(&Key::Character("6".into()),Some("6"));
    frame(&mut app,"hours-demo-entry",|a|matches!(a,Action::PreviewTime));
    frame(&mut app,"hours-demo-preview",|a|matches!(a,Action::Submit));
    frame(&mut app,"hours-demo-review",|a|matches!(a,Action::Decide(_,true)));
    assert_eq!(app.desk.as_ref().unwrap().report["watches"]["scope"]["rows"][0]["remaining"],-2.0);
    frame(&mut app,"hours-demo-done",|a|matches!(a,Action::Sample));
    assert_eq!(app.store.record_cursor().unwrap(),0);
    frame(&mut app,"sales-start",|a|matches!(a,Action::Automation));
    frame(&mut app,"sales-rule",|a|matches!(a,Action::SetAutomation(true)));
    frame(&mut app,"sales-ready",|a|matches!(a,Action::Review(0)));
    frame(&mut app,"sales-draft",|a|matches!(a,Action::Back));
    frame(&mut app,"sales-enabled",|a|matches!(a,Action::Automation));
    frame(&mut app,"sales-pause",|a|matches!(a,Action::SetAutomation(false)));
    assert!(app.desk.as_ref().unwrap().pending.is_empty());
    assert_eq!(app.store.sales_workflow().unwrap()["enabled"],false);
    frame(&mut app,"practice",|a|matches!(a,Action::Draft("D1",_)));
    frame(&mut app,"simulate",|a|matches!(a,Action::Submit));
    frame(&mut app,"review",|a|matches!(a,Action::Decide(_,true)));
    assert_eq!(app.desk.as_ref().unwrap().report["watches"]["follow_up"]["rows"][0]["status"],"covered");
    assert_eq!(app.store.record_watch().unwrap()["at"],0);
    frame(&mut app,"saved",|a|matches!(a,Action::Automation));
    frame(&mut app,"sales-retry",|a|matches!(a,Action::FreshAutomation));
    frame(&mut app,"sales-practice",|a|matches!(a,Action::Review(0)));
    frame(&mut app,"sales-approve",|a|matches!(a,Action::Decide(_,true)));
    assert_eq!(app.desk.as_ref().unwrap().report["watches"]["follow_up"]["rows"][0]["status"],"covered");
    assert_eq!(app.store.record_cursor().unwrap(),0);
    frame(&mut app,"sales-done",|a|matches!(a,Action::Open));
    frame(&mut app,"company",|a|matches!(a,Action::New));
    frame(&mut app,"setup",|a|matches!(a,Action::Back));
    app.company_action(Action::Close);
    app.press("guided".into());
    let agent=app.desk.as_mut().unwrap().agent.take();
    frame(&mut app,"offline",|a|matches!(a,Action::Back));
    app.company_action(Action::Guide);
    app.desk.as_mut().unwrap().agent=agent;
    frame(&mut app,"guide",|a|matches!(a,Action::Pick(Area::Projects)));
    app.desk.as_mut().unwrap().form=Some(["Lumen".into(),"Alex".into(),"Launch".into(),"42".into()]);
    frame(&mut app,"project-form",|a|matches!(a,Action::Save));
    frame(&mut app,"projects",|a|matches!(a,Action::Follow(..)));
    app.desk.as_mut().unwrap().person="Jordan".into();
    frame(&mut app,"owner",|a|matches!(a,Action::Assign));
    frame(&mut app,"assignment",|a|matches!(a,Action::Submit));
    frame(&mut app,"approval",|a|matches!(a,Action::Decide(_,true)));
    app.company_action(Action::Close);
    app.company_action(Action::Open);
    assert!(app.desk.as_ref().unwrap().owners.values().any(|s|s=="Jordan"));
    frame(&mut app,"assigned",|a|matches!(a,Action::Guide));
    frame(&mut app,"next",|a|matches!(a,Action::Pick(Area::Invoices)));
    assert_eq!(app.desk.as_ref().unwrap().focus,1);
    app.company_action(Action::Guide);
    let desk=app.desk.as_mut().unwrap();
    desk.brief="Other client Alex invoice INV-24".into();
    desk.consume_answer(Ok(r#"{"area":"invoice","company":"Other"}"#.into()));
    assert!(desk.form.is_none());
    desk.brief="Lumen client Alex invoice INV-24".into();
    desk.consume_answer(Ok(r#"{"area":"invoice","client":"Alex","item":"INV-24","amount":"24"}"#.into()));
    assert_eq!(desk.focus,3);
    app.company_action(Action::Save);
    assert_eq!(app.store.record_watch().unwrap()["at"],2);
    app.desk.as_mut().unwrap().form.as_mut().unwrap()[3]="1700".into();
    frame(&mut app,"invoice",|a|matches!(a,Action::Save));
    frame(&mut app,"invoices",|a|matches!(a,Action::Guide));
    frame(&mut app,"recommend",|a|matches!(a,Action::Switch(Area::Invoices)));
    frame(&mut app,"collection",|a|matches!(a,Action::Follow(..)));
    frame(&mut app,"reminder",|a|matches!(a,Action::Submit));
    frame(&mut app,"review-reminder",|a|matches!(a,Action::Decide(_,true)));
    assert_eq!(app.desk.as_ref().unwrap().recommendation(),None);
    let enter=|app:&mut App,value:&str|{
        app.desk.as_mut().unwrap().input(&Key::Character(value.into()),Some(value),ModifiersState::empty());
    };
    app.company_action(Action::Guide);
    app.desk.as_mut().unwrap().agent=None;
    enter(&mut app,"Every shipment needs a signed receipt.");
    frame(&mut app,"rule",|a|matches!(a,Action::Custom));
    assert_eq!(app.desk.as_ref().unwrap().focus,3);
    enter(&mut app,"SH-104");
    frame(&mut app,"design",|a|matches!(a,Action::Confirm));
    frame(&mut app,"confirm",|a|matches!(a,Action::Edit));
    assert!(app.store.processes(&app.store.record_watch().unwrap()).unwrap().is_empty());
    frame(&mut app,"edit",|a|matches!(a,Action::Confirm));
    frame(&mut app,"create",|a|matches!(a,Action::Install));
    frame(&mut app,"new-board",|a|matches!(a,Action::Entry(Some(_))));
    enter(&mut app,"Receipt R-97, signed by Alex");
    frame(&mut app,"proof",|a|matches!(a,Action::Link));
    frame(&mut app,"link",|a|matches!(a,Action::Submit));
    frame(&mut app,"decision",|a|matches!(a,Action::Decide(_,true)));
    frame(&mut app,"linked",|a|matches!(a,Action::Entry(None)));
    enter(&mut app,"SH-105");
    frame(&mut app,"another",|a|matches!(a,Action::Link));
    drop(app);
    let mut app=App::new("origin".into()).unwrap();
    app.press("guided".into());
    frame(&mut app,"suggest",|a|matches!(a,Action::Board(_)));
    assert!(app.desk.as_ref().unwrap().references.values().any(|v|v=="Receipt R-97, signed by Alex"));
    frame(&mut app,"restored",|a|matches!(a,Action::Directory));
    frame(&mut app,"workflows",|a|matches!(a,Action::Switch(Area::Projects)));
    frame(&mut app,"return",|a|matches!(a,Action::Directory));
    app.company_action(Action::Close);
    app.arrive("pipeline_1".into());
    app.press("kit_connect".into());
    frame(&mut app,"import-sales",|a|matches!(a,Action::FlowSave));
    assert_eq!(app.space,"company_pipeline","{:?}",app.message);
    app.check_layout("company-sales",1280.,800.,1.);
    let p=app.proj.as_ref().unwrap();
    assert!(p.faults.is_empty(),"{:?}",p.faults);
    assert_eq!(p.get("pending_value","text").unwrap().text(),"3");
    app.press("kit_work".into());
    let find=|app:&App,tab:&str,key:&str,value:&str|app.store.live_board().unwrap()[tab].as_array().unwrap().iter().position(|r|r[key]==value).unwrap();
    let i=find(&app,"sales","client","June Studio");
    app.company_action(Action::FlowStart(i));
    enter(&mut app,"Jordan");
    app.key_pressed(&Key::Named(NamedKey::Tab),None);
    enter(&mut app,"24");
    frame(&mut app,"win-deal",|a|matches!(a,Action::FlowPreview));
    frame(&mut app,"win-review",|a|matches!(a,Action::FlowSave));
    frame(&mut app,"linked-project",|a|matches!(a,Action::FlowStart(_)));
    app.company_action(Action::FlowTab("sales"));
    app.company_action(Action::FlowStart(i));
    enter(&mut app,"Customer approval #453");
    app.key_pressed(&Key::Named(NamedKey::Tab),None);
    enter(&mut app,"INV-108");
    frame(&mut app,"deliver-deal",|a|matches!(a,Action::FlowPreview));
    frame(&mut app,"delivery-review",|a|matches!(a,Action::FlowSave));
    frame(&mut app,"invoice-board",|a|matches!(a,Action::FlowApp));
    assert_eq!(app.space,"company_invoices");
    app.check_layout("company-invoices",1280.,800.,1.);
    assert_eq!(app.proj.as_ref().unwrap().get("pending_value","text").unwrap().text(),"2");
    app.press("kit_work".into());
    app.company_action(Action::Close);
    assert_eq!(app.company_priority["code"],"open_balance");
    app.company_action(Action::Open);
    frame(&mut app,"company-priority",|a|matches!(a,Action::Live("priority")));
    assert_eq!(app.desk.as_ref().unwrap().flow.as_ref().unwrap().tab,"checks");
    let mut other=Store::open(&db_path(),None).unwrap();
    let reminder=other.live_plan(&json!({"at":other.record_cursor().unwrap(),"step":"follow_up","id":app.company_priority["id"]})).unwrap();
    other.record_write(&reminder["request"],false).unwrap();
    assert!(app.poll());
    assert_ne!(app.company_priority["code"],"open_balance");
    let board=&app.desk.as_ref().unwrap().flow.as_ref().unwrap().board;
    assert_eq!(board["at"],other.record_cursor().unwrap());
    assert!(board["checks"].as_array().unwrap().iter().any(|c|c["reminder_saved"]==true));
    drop(other);
    frame(&mut app,"priority-refreshed",|a|matches!(a,Action::FlowTab("invoices")));
    app.company_action(Action::FlowStart(find(&app,"invoices","title","INV-108")));
    frame(&mut app,"paid-review",|a|matches!(a,Action::FlowSave));
    app.company_action(Action::Close);
    assert_eq!(app.proj.as_ref().unwrap().get("pending_value","text").unwrap().text(),"1");
    drop(app);
    let mut app=App::new("company_pipeline".into()).unwrap();
    app.check_layout("company-reopen",1280.,800.,1.);
    assert_eq!(app.proj.as_ref().unwrap().get("pending_value","text").unwrap().text(),"2");
    assert_eq!(app.world.spaces["pipeline_1"]["entries"]["value"][1][4],1);
    app.company_action(Action::Open);
    frame(&mut app,"company-live",|a|matches!(a,Action::Live("board")));
    frame(&mut app,"sales-complete",|a|matches!(a,Action::FlowTab("invoices")));
    frame(&mut app,"receivables",|a|matches!(a,Action::FlowMap));
    let path=db_path().with_extension("csv");
    std::fs::write(&path,"invoice,client,status,usd\n0007,Harbor,Unpaid,23.45\n").unwrap();
    app.dropped(path.clone());
    assert!(app.attached.is_empty());
    frame(&mut app,"map-file",|a|matches!(a,Action::FlowUse));
    frame(&mut app,"preview-file",|a|matches!(a,Action::FlowSave));
    assert_eq!(app.space,"company_invoices");
    let j=find(&app,"invoices","title","0007");
    assert_eq!(app.store.live_board().unwrap()["invoices"][j]["cents"],2345);
    app.press("kit_work".into());
    std::fs::write(&path,"invoice,client,status,usd\n0007,Harbor,Paid,23.45\n").unwrap();
    app.dropped(path);
    frame(&mut app,"reconcile",|a|matches!(a,Action::FlowMatch));
    frame(&mut app,"mapped-payment",|a|matches!(a,Action::FlowUse));
    frame(&mut app,"review-payment",|a|matches!(a,Action::FlowSave));
    assert_eq!(app.store.live_board().unwrap()["invoices"][j]["detail"],"Paid");
    app.company_action(Action::Close);
    app.company_action(Action::Open);
    app.company_action(Action::Switch(Area::Projects));
    frame(&mut app,"project-budget",|a|matches!(a,Action::Hours));
    frame(&mut app,"enable-hours",|a|matches!(a,Action::EnableHours));
    frame(&mut app,"hours",|a|matches!(a,Action::LogTime(_)));
    enter(&mut app,"45");
    frame(&mut app,"time-entry",|a|matches!(a,Action::PreviewTime));
    frame(&mut app,"time-preview",|a|matches!(a,Action::Submit));
    frame(&mut app,"time-review",|a|matches!(a,Action::ToggleReceipt));
    frame(&mut app,"time-export",|a|matches!(a,Action::Decide(_,true)));
    frame(&mut app,"receipt",|a|matches!(a,Action::Deliver(_)));
    assert_eq!(app.store.test_receipts().unwrap()[0]["status"],"delivered");
    app.company_action(Action::Hours);
    frame(&mut app,"time-result",|a|matches!(a,Action::Back));
    app.company_action(Action::Close);
    super::files::walkthrough(&mut app);
    drop(app);
    // Exercise first use in an independent empty company inside the private test home.
    let mut app=App::new("origin".into()).unwrap();
    let fresh=db_path().with_file_name("repairs.db");
    let seed=include_str!("../../../worlds/initial.json");
    app.store=Store::open(&fresh,Some(seed)).unwrap();
    app.reload_records();
    app.onboard=false;
    app.light=true;
    let path=db_path().with_file_name("repairs.csv");
    let csv=include_str!("../../../demo/repairs.csv");
    std::fs::write(&path,csv).unwrap();
    app.dropped(path.clone());
    let start=Instant::now();
    while !app.files.loaded.contains_key(&path){
        assert!(start.elapsed()<Duration::from_secs(5));
        app.files.poll(&app.attached,None);
        std::thread::sleep(Duration::from_millis(5));
    }
    app.check_layout("mvp-drop",1280.,800.,1.);
    let click_gaps=|app:&mut App|{
        let _=app.overlays(0.);
        let hit=app.presses.iter().find(|(_,a)|matches!(a,Press::File(files::Action::Gaps))).expect("Review gaps").0;
        app.click(hit.center(),false);
    };
    click_gaps(&mut app);
    enter(&mut app,"Northstar");
    std::fs::write(&path,format!("{csv}\n")).unwrap();
    app.company_action(Action::TrackGaps);
    assert!(app.desk.as_ref().unwrap().note.contains("File changed"));
    assert_eq!(app.store.record_cursor().unwrap(),0);
    app.company_action(Action::Close);
    app.clear_files();
    std::fs::write(&path,csv).unwrap();
    app.dropped(path.clone());
    while !app.files.loaded.contains_key(&path){
        assert!(start.elapsed()<Duration::from_secs(10));
        app.files.poll(&app.attached,None);
        std::thread::sleep(Duration::from_millis(5));
    }
    click_gaps(&mut app);
    enter(&mut app,"Northstar");
    frame(&mut app,"mvp-review",|a|matches!(a,Action::TrackGaps));
    let d=app.desk.as_ref().unwrap();
    assert!(d.panel==Panel::Board,"{}",d.note);
    let workflow=d.current.clone();
    assert_eq!(d.report["watches"][&workflow]["rows"].as_array().unwrap().len(),3);
    frame(&mut app,"mvp-workflow",|a|matches!(a,Action::Entry(Some(_))));
    enter(&mut app,"Approved inspection reference");
    app.company_action(Action::Link);
    app.company_action(Action::Submit);
    app.company_action(Action::Decide(1,true));
    drop(app);
    let mut reopened=App::new("origin".into()).unwrap();
    reopened.store=Store::open(&fresh,None).unwrap();
    reopened.onboard=false;
    reopened.reload_records();
    reopened.refresh_side_tables();
    assert_eq!(reopened.workflow_summary.label.as_deref(),Some("Inspection report · 2 missing"));
    let click_notice=|app:&mut App,pending:bool|{
        app.check_layout("repeat-home",1280.,800.,1.);
        let hit=app.presses.iter().find_map(|(r,p)|match p{
            Press::Company(Action::Outstanding) if !pending=>Some(*r),
            Press::Company(Action::Pending) if pending=>Some(*r),
            _=>None
        }).expect("Home review shortcut");
        app.click(hit.center(),false);
    };
    click_notice(&mut reopened,false);
    assert_eq!(reopened.desk.as_ref().unwrap().current,workflow);
    let rows=reopened.desk.as_ref().unwrap().report["watches"][&workflow]["rows"].as_array().unwrap();
    assert_eq!(rows.iter().filter(|r|r["status"]=="missing").count(),2);
    assert_eq!(rows.iter().filter(|r|r["status"]=="covered").count(),1);
    assert_eq!(rows[0]["fields"]["title"],"RP-107");
    assert_eq!(std::fs::read_to_string(&path).unwrap(),csv);
    frame(&mut reopened,"mvp-reopened",|a|matches!(a,Action::Close));
    assert!(reopened.desk.is_none());
    reopened.reload_records();
    let before=reopened.store.record_cursor().unwrap();
    for (id,expected) in [("RP-110",4),("RP-110",4),("RP-111",5)] {
        let update=format!("Repair ID,Equipment,Inspection report\nRP-105,A,X\nRP-107,B,Y\nRP-109,C,Z\n{id},D,\n");
        std::fs::write(&path,&update).unwrap();
        reopened.dropped(path.clone());
        let start=Instant::now();
        while !reopened.files.loaded.contains_key(&path){
            assert!(start.elapsed()<Duration::from_secs(5));
            reopened.files.poll(&reopened.attached,None);
            std::thread::sleep(Duration::from_millis(5));
        }
        reopened.check_layout("repeat-drop",1280.,800.,1.);
        click_gaps(&mut reopened);
        assert_eq!(reopened.desk.as_ref().unwrap().gaps.as_ref().unwrap().options[0].ids,[id]);
        frame(&mut reopened,"repeat-review",|a|matches!(a,Action::TrackGaps));
        let report=reopened.store.record_watch().unwrap();
        let rows=report["watches"][&workflow]["rows"].as_array().unwrap();
        assert_eq!(rows.len(),expected);
        assert_eq!(rows.iter().filter(|r|r["status"]=="covered").count(),1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(),update);
        reopened.company_action(Action::Close);
    }
    assert_eq!(reopened.store.record_cursor().unwrap(),before+2);
    assert_eq!(reopened.workflow_summary.label.as_deref(),Some("Inspection report · 4 missing"));
    reopened.clear_files();
    click_notice(&mut reopened,false);
    frame(&mut reopened,"remaining",|a|matches!(a,Action::Entry(Some(_))));
    enter(&mut reopened,"IR-107");
    reopened.company_action(Action::Link);
    reopened.company_action(Action::Submit);
    reopened.company_action(Action::Close);
    assert_eq!(reopened.store.record_cursor().unwrap(),before+2);
    click_notice(&mut reopened,true);
    assert!(reopened.desk.as_ref().unwrap().review.is_some());
    frame(&mut reopened,"resume-review",|a|matches!(a,Action::Decide(_,true)));
    assert_eq!(reopened.workflow_summary.label.as_deref(),Some("Inspection report · 3 missing"));
    assert!(!reopened.record_notice);
}

#[test]
fn workflow_summary_tracks_multiple_rules_and_clears_after_approval(){
    let mut db=Store::memory(None).unwrap();
    assert!(WorkflowSummary::read(&db).unwrap().label.is_none());
    let one=db.create_process(0,["Studio","Order","Receipt","A"]).unwrap();
    let two=db.track_gaps(1,"Studio","Repair","Inspection",&["B".into(),"C".into()]).unwrap();
    assert_eq!(WorkflowSummary::read(&db).unwrap().label.as_deref(),Some("3 missing across 2 workflows"));
    let mut d=Desk::default();
    d.perform(&mut db,Action::Outstanding).unwrap();
    assert!(d.panel==Panel::Directory);
    assert_eq!(d.flows[0].key,two.key);
    for p in [&two,&two,&one]{
        let report=db.record_watch().unwrap();
        let row=report["watches"][&p.key]["rows"].as_array().unwrap().iter().find(|r|r["status"]=="missing").unwrap();
        let req=db.proof_draft(db.record_cursor().unwrap(),&p.key,row["id"].as_str().unwrap(),"checked").unwrap();
        let proposal=db.record_write(&req,true).unwrap();
        db.record_decide(proposal["proposal"].as_i64().unwrap(),true).unwrap();
    }
    assert!(WorkflowSummary::read(&db).unwrap().label.is_none());
    d.perform(&mut db,Action::Outstanding).unwrap();
    assert!(d.panel==Panel::Directory);
    assert!(d.current.is_empty());
}

#[test]
fn first_workflow_can_be_custom(){
    let mut db=Store::memory(None).unwrap();
    let mut desk=Desk::default();
    desk.perform(&mut db,Action::Guide).unwrap();
    desk.brief="At Lumen every return needs an inspection. First return RT-8.".into();
    desk.consume_answer(Ok(r#"{"area":"custom","company":"Lumen","subject":"return","requirement":"an inspection","item":"RT-8"}"#.into()));
    desk.perform(&mut db,Action::Confirm).unwrap();
    desk.perform(&mut db,Action::Install).unwrap();
    assert_eq!(desk.company.as_deref(),Some("Lumen"));
    let mut reopened=Desk::default();
    reopened.perform(&mut db,Action::Open).unwrap();
    assert!(reopened.panel==Panel::Directory);
    assert_eq!(reopened.priority().unwrap().subject,"return");
    reopened.perform(&mut db,Action::Guide).unwrap();
    reopened.perform(&mut db,Action::Pick(Area::Sales)).unwrap();
    assert_eq!(reopened.focus,1);
}
