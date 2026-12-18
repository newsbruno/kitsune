// Native controls own confirmation. No generated action can apply a plan.
use super::*;

#[derive(Default)]
pub(super) struct Flow {
    watched:Option<String>,
    pub reconcile:bool,
    pub tables:Vec<columns::Table>,
    pub board:J,
    pub tab:&'static str,
    pub step:String,
    pub context:String,
    pub input:J,
    pub fields:Vec<(&'static str,&'static str,String)>,
    pub plan:Option<J>,
    pub page:usize,
    pub focus:usize,
    pub caret:usize,
    select:bool,
}
impl Flow {
    pub fn key(&mut self,key:&Key,text:Option<&str>,mods:ModifiersState){
        if self.fields.is_empty() || self.plan.is_some(){return}
        if matches!(key,Key::Named(NamedKey::Tab|NamedKey::Enter)){
            let n=self.fields.len();
            self.focus=(self.focus+if mods.shift_key(){n-1}else{1})%n;
            self.caret=usize::MAX;
            self.select=false;
            return
        }
        let v=&mut self.fields[self.focus].2;
        let old=v.clone();
        edit_keys(v,&mut self.caret,&mut self.select,key,text,mods.super_key()||mods.control_key(),mods.alt_key(),mods.shift_key(),false);
        if v.chars().count()>64 || v.chars().any(char::is_control){*v=old;self.caret=usize::MAX;}
    }
    fn begin(&mut self,step:&str,id:J){
        self.watched=None;
        self.input=json!({"at":self.board["at"],"step":step,"id":id});
        self.step=step.into();
        self.fields.clear();
        self.plan=None;
        self.focus=0;
        self.caret=usize::MAX;
        self.select=false;
        self.page=0;
        if self.board["company"].is_null(){self.fields.push(("company","Company name",String::new()));}
        let extra=match step{
            "assign_owner"=>vec![("owner","Project owner")],
            "win"=>vec![("owner","Project owner"),("hours","Estimated hours")],
            "deliver"|"create_invoice"=>vec![("receipt","Delivery approval or receipt reference"),("number","Invoice number")],
            _=>vec![]
        };
        for (k,l) in extra{self.fields.push((k,l,String::new()));}
    }
    pub fn open(db:&Store,tab:&'static str)->Result<Self,Reject>{
        Ok(Self{tab,board:db.live_board()?,..Default::default()})
    }
    pub fn import(&mut self,entries:&J)->Result<(),Reject>{
        let rows=entries.as_array().filter(|v|v.first()==Some(&json!("list")) && v.len()<=101)
            .ok_or_else(||Reject::new("import","Use a tracker with up to 100 rows."))?;
        let mut data=vec![];
        for row in &rows[1..]{
            if !row.is_array() || row.as_array().unwrap().len()!=5 || row[0]!="list" {
                return Err(Reject::new("import","This layout changed. Check the columns before importing."))
            }
            data.push(json!({"client":row[1],"title":row[2],"usd":row[3],"stage":row[4]}));
        }
        self.begin(self.tab,J::Null);
        self.context=format!("{} rows · Client, {}, USD and status. Original app stays separate.",data.len(),
            if self.tab=="sales"{"next step as deal title"}else{"invoice number"});
        self.input["rows"]=json!(data);
        self.input["reconcile"]=json!(self.reconcile);
        Ok(())
    }
    fn preview(&mut self,db:&Store)->Result<(),Reject>{
        for (k,_,value) in &self.fields{
            self.input[*k]=if *k=="hours"{json!(value.trim().parse::<u64>().ok())}else{json!(value.trim())};
        }
        self.plan=Some(db.live_plan(&self.input)?);
        self.page=0;
        Ok(())
    }
}

impl App {
    pub(crate) fn flow_file(&mut self,path:&std::path::Path)->bool{
        let Some(d)=self.desk.as_mut() else{return false};
        let Some(f)=d.flow.as_mut() else{return false};
        if d.sample.is_some(){d.note="Open your own company to import a file.".into();return true}
        if !f.step.is_empty() && f.step!="map"{d.note="Finish reviewing changes before importing a file.".into();return true}
        match columns::Table::csv(path,f.tab){
            Ok((table,tab))=>{f.tab=tab;f.tables=vec![table];f.step="map".into();d.note.clear();}
            Err(e)=>d.note=e.message
        }
        true
    }
    pub(crate) fn flow_action(&mut self,action:Action)->Result<(),Reject>{
        let d=self.desk.get_or_insert_with(Desk::default);
        d.note.clear();
        if matches!(action,Action::Live("practice")){
            let mut practice=Store::memory(None)?;
            let plan=practice.live_plan(&json!({"at":0,"step":"sales","company":"Practice · Northstar",
                "rows":[{"client":"June Studio","title":"Website redesign","usd":2800,"stage":1}]}))?;
            practice.record_write(&plan["request"],false)?;
            d.flow=Some(Flow::open(&practice,"sales")?);
            d.sample=Some(practice);
            d.note="Start with Win & assign. Closing this practice discards the changes.".into();
            return Ok(())
        }
        let practice=d.sample.is_some();
        if practice && !matches!(action,Action::FlowTab(_)|Action::FlowPage(_)|Action::FlowStart(_)|Action::FlowBilling(_)|Action::FlowEdit|Action::FlowSave|Action::FlowFocus(_)|Action::FlowPreview){
            return Err(Reject::new("sample","Return to your company first."))
        }
        let db=d.sample.as_mut().unwrap_or(&mut self.store);
        if let Action::Live(mode)=action{
            if mode=="watched"{
                let (stamp,rows,status)=self.watches.first().and_then(|w|w.review())
                    .ok_or_else(||Reject::new("source","Wait for the file to refresh and review it again."))?;
                let invoices=self.watches.first().is_some_and(|w|w.invoices());
                let tab=if invoices{"invoices"}else{"sales"};
                let mut flow=Flow::open(db,tab)?;
                flow.begin(tab,J::Null);
                flow.input["reconcile"]=json!(invoices);
                flow.context=if invoices{status}else{format!("{status} orders")};
                flow.watched=Some(stamp);
                flow.input["watched"]=json!(true);
                flow.input["rows"]=json!(rows);
                if flow.fields.is_empty(){flow.preview(db)?;}
                d.flow=Some(flow);
                return Ok(())
            }
            if mode=="priority"{
                d.flow=Some(Flow::open(db,"checks")?);
                return Ok(())
            }
            let sale=self.space.starts_with("pipeline_") || self.space=="company_pipeline";
            let mut flow=Flow::open(db,if sale{"sales"}else{"invoices"})?;
            if mode=="import"{
                if !sale && !self.space.starts_with("invoices_"){return Err(Reject::new("import","Use an invoice or sales starter."))}
                flow.import(&self.world.spaces[&self.space]["entries"]["value"])?;
                if flow.fields.is_empty(){flow.preview(db)?;}
            }else if mode=="board" && self.space!="company_invoices"{flow.tab="sales";}
            d.flow=Some(flow);
            return Ok(())
        }
        let Some(f)=d.flow.as_mut() else{return Ok(())};
        match action{
            Action::FlowTab(tab)=>*f=Flow::open(db,tab)?,
            Action::FlowMatch=>f.reconcile=!f.reconcile,
            Action::FlowMap=>{
                f.tables=columns::Table::app(self.world.space(&self.space)?,f.tab=="sales");
                f.step="map".into();
            }
            Action::FlowColumn(i) if !f.tables.is_empty()=>{
                if i==4{f.tables.rotate_left(1)}else{f.tables[0].cycle(i);}
            }
            Action::FlowUse if !f.tables.is_empty()=>{
                let entries=f.tables[0].entries(f.tab=="sales")?;
                f.import(&entries)?;
                if f.fields.is_empty(){
                    if let Err(e)=f.preview(db){f.step="map".into();return Err(e)}
                }
            }
            Action::FlowPage(page)=>f.page=page,
            Action::FlowFocus(i) if i<f.fields.len()=>{f.focus=i;f.caret=usize::MAX;f.select=false;},
            Action::FlowStart(i)|Action::FlowBilling(i) if f.tab=="checks"=>{
                let check=&f.board["checks"][i];
                let mut current=Flow::open(db,"checks")?;
                if current.board["at"]!=f.board["at"] || check.is_null() || current.board["checks"][i]!=*check {
                    *f=current;
                    d.note="Records changed. Review the updated list.".into();
                    return Ok(())
                }
                if matches!(action,Action::FlowBilling(_)) {
                    if current.board["builder"]!=true{return Ok(())}
                    let Some(step)=check["billing_step"].as_str() else{return Ok(())};
                    current.begin(step,check["id"].clone());
                    if step=="create_invoice" {
                        current.context=format!("{} · {} · {}",check["client"].as_str().unwrap_or(""),
                            check["title"].as_str().unwrap_or(""),check["impact"]["display"].as_str().unwrap_or(""));
                        current.fields[0].2=check["receipt"].as_str().unwrap_or("").to_owned();
                    }else{current.preview(db)?;}
                    *f=current;
                    return Ok(())
                }
                if current.board["builder"]==true {
                    let step=match check["code"].as_str(){
                        Some("missing_project")=>Some("win"),
                        Some("missing_owner")=>Some("assign_owner"),
                        _=>None
                    };
                    if let Some(step)=step {
                        current.begin(step,check["id"].clone());
                        current.context=format!("{} · {} · {}",check["client"].as_str().unwrap_or(""),
                            check["title"].as_str().unwrap_or(""),check["detail"].as_str().unwrap_or(""));
                        *f=current;
                        return Ok(())
                    }
                }
                let tab=if check["tab"]=="invoices"{"invoices"}else{"sales"};
                let rows=current.board[tab].as_array_mut().unwrap();
                let index=rows.iter().position(|row|row["id"]==check["target"])
                    .ok_or_else(||Reject::new("source","Linked record missing. Refresh the board."))?;
                rows.swap(0,index);
                current.tab=tab;
                d.note=format!("First row · {}",check["impact"]["next"].as_str().unwrap_or("Review the linked record."));
                *f=current;
            }
            Action::FlowStart(i)=>{
                let r=f.board[f.tab][i].clone();
                let step=r["step"].as_str().unwrap_or("");
                if !matches!(step,"win"|"deliver"|"pay"){return Ok(())}
                f.begin(step,r["id"].clone());
                if practice{
                    for (k,_,v) in &mut f.fields{
                        *v=match *k{"owner"=>"Jordan","hours"=>"24","receipt"=>"Approved by June Studio","number"=>"INV-108",_=>""}.into();
                    }
                }
                f.context=format!("{}  ·  {}  ·  ${:.2}",r["client"].as_str().unwrap_or(""),r["title"].as_str().unwrap_or(""),r["cents"].as_f64().unwrap_or(0.)/100.);
                if f.fields.is_empty(){f.preview(db)?;}
            }
            Action::FlowApp=>{
                if f.board["ready"]==true{
                    let sale=f.tab=="sales";
                    self.open_company_app(sale);
                    return Ok(())
                }
                f.begin("connect",J::Null);
                f.context="Set up shared sales, projects and invoices. No sample rows will be added.".into();
                if f.fields.is_empty(){f.preview(db)?;}
            }
            Action::FlowPreview=>f.preview(db)?,
            Action::FlowEdit=>{f.plan=None;f.page=0;}
            Action::FlowSave=>{
                let Some(plan)=f.plan.as_ref() else{return Ok(())};
                if let Some(expected)=&f.watched{
                    let current=self.watches.first().and_then(|w|w.review());
                    if !current.is_some_and(|(stamp,rows,_)|&stamp==expected && json!(rows)==f.input["rows"]){
                        return Err(Reject::new("source","File changed or stopped. Reopen Files to review the latest rows."))
                    }
                }
                let request=&plan["request"];
                if request["ops"].as_array().is_some_and(|v|!v.is_empty()){
                    if f.board["owner"]!=true{
                        if plan["setup"]==true{return Err(Reject::new("access","Ask an owner to set up the company views first."))}
                        db.record_write(request,true)?;
                        if f.watched.is_some(){if let Some(w)=self.watches.first_mut(){w.accepted();}}
                        *f=Flow::open(db,f.tab)?;
                        d.note="Submitted for owner review. Company records are unchanged.".into();
                        return Ok(())
                    }
                    db.record_write(request,false)?;
                }
                if f.watched.is_some(){if let Some(w)=self.watches.first_mut(){w.accepted();}}
                let launch=matches!(f.step.as_str(),"sales"|"invoices"|"connect");
                let tab=if f.step=="deliver"{"invoices"}else{f.tab};
                *f=Flow::open(db,tab)?;
                if practice{
                    d.note=match f.tab{
                        "checks"=>"Saved in practice. Review is up to date.",
                        "sales"=>"Project assigned. Choose Confirm delivery when the client approves.",
                        _ if f.board["invoices"][0]["detail"]=="Paid"=>"Paid. Click Sales to see the payment on the original deal.",
                        _=>"Invoice created. Record payment to update the original deal."
                    }.into();
                    return Ok(())
                }
                d.note="Saved to Company. No message was sent.".into();
                self.reload_records();
                if launch{self.open_company_app(tab=="sales");}
            }
            _=>{}
        }
        Ok(())
    }

    pub(crate) fn refresh_company_priority(&mut self){
        self.company_priority=J::Null;
        self.workflow_summary=WorkflowSummary::default();
        if self.record_cursor<=0{return}
        self.workflow_summary=WorkflowSummary::read(&self.store).unwrap_or_default();
        let Ok(mut board)=self.store.live_board() else{return};
        self.company_priority=board["priority"].clone();
        // Refresh a read-only list only. Never replace an edit or an approval in progress.
        if let Some(d)=self.desk.as_mut().filter(|d|d.sample.is_none()){
            if let Some(f)=d.flow.as_mut().filter(|f|f.tab=="checks" && f.step.is_empty() && f.plan.is_none() && f.board["at"]!=board["at"]){
                f.board=board.take();
                f.page=0;
                d.note="Records changed. Review is up to date.".into();
            }
        }
    }

    pub(crate) fn reload_records(&mut self){
        self.record_cursor=self.store.record_cursor().unwrap_or(-1);
        self.refresh_company_priority();
        match self.store.read_live(){
            Ok((rev,mut world))=>{
                if self.light{lighten(&mut world);}
                self.rev=rev;
                self.world=world;
                self.rebuild(false);
            }
            Err(e)=>self.say(e.message)
        }
    }
}
