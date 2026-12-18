// Local reminders use date-only ISO values. A payment here is a claim in a file.
use medium_store::{Store,stream::Sample};
use serde_json::{Value as J,json};
use std::collections::BTreeMap;

#[derive(Clone,Copy,PartialEq)]
pub enum Kind{Invoice,Project}

impl Kind{
    pub fn name(self)->&'static str{if self==Self::Invoice{"Invoice"}else{"Project"}}
    pub fn sentence(self,days:u8)->String{
        format!("{} alerts · due within {days} days",self.name())
    }
    pub fn days(self,text:&str)->Option<u8>{
        [0,7,30].into_iter().find(|n|text==self.sentence(*n))
    }
}

#[derive(Clone)]
struct Item{
    title:String,client:String,owner:String,date:String,closed:bool,cents:u64,order:String,
}

fn date_ok(s:&str)->bool{
    if s.len()!=10 || !s.bytes().enumerate().all(|(i,c)|if i==4||i==7{c==b'-'}else{c.is_ascii_digit()}){return false}
    let y=s[..4].parse::<u32>().unwrap();
    let m=s[5..7].parse::<usize>().unwrap();
    let d=s[8..].parse::<u32>().unwrap();
    let leap=y%4==0 && (y%100!=0 || y%400==0);
    y>0 && m<=12 && d>0 && d<=[0,31,28+u32::from(leap),31,30,31,30,31,31,30,31,30,31][m]
}

type Rows=BTreeMap<String,Item>;

fn read(sample:&Sample,kind:Kind)->Result<Rows,String>{
    if sample.raw.len()!=sample.table.total || sample.width>24 || sample.table.total>100{
        return Err("Use up to 100 rows and 24 columns for alerts.".into())
    }
    let col=|name:&str|->Result<usize,String>{
        let mut found=sample.table.columns.iter().enumerate().filter(|(_,c)|c.eq_ignore_ascii_case(name));
        let i=found.next().ok_or_else(||format!("Add a {name} column."))?.0;
        if found.next().is_some(){return Err(format!("Duplicate {name} columns."))}
        Ok(i)
    };
    let invoice=kind==Kind::Invoice;
    let (id,client,status,date)=(col(kind.name())?,col("Client")?,col("Status")?,col(if invoice{"Due date"}else{"Deadline"})?);
    let reference=sample.table.columns.iter().position(|c|c.eq_ignore_ascii_case("Order"));
    let amount=if invoice{Some(col("Amount")?)}else{None};
    let owner=if invoice{None}else{sample.table.columns.iter().position(|c|c.eq_ignore_ascii_case("Owner"))};
    let mut result=Rows::new();
    for (i,row) in sample.raw.iter().enumerate(){
        let line=i+2;
        let cell=|k:usize|row.get(k).map_or("",|s|s.trim());
        let (title,who,day)=(cell(id),cell(client),cell(date));
        if [title,who].iter().any(|s|s.is_empty()||s.chars().count()>64||s.chars().any(char::is_control)){
            return Err(format!("Check the reference and client on row {line}."))
        }
        if !date_ok(day){return Err(format!("Use YYYY-MM-DD on row {line}."))}
        let closed=match (invoice,cell(status).to_ascii_lowercase().as_str()){
            (true,"paid")|(false,"completed"|"done"|"cancelled"|"canceled")=>true,
            (true,"unpaid"|"open"|"overdue"|"reminded")|(false,"open"|"active"|"in progress"|"planned"|"not started"|"blocked")=>false,
            _=>return Err(format!("Check the status on row {line}."))
        };
        let mut cents=0;
        if let Some(a)=amount{
            let s=cell(a);
            let (whole,part)=s.split_once('.').unwrap_or((s,"0"));
            if whole.is_empty() || part.is_empty() || part.len()>2 || !whole.bytes().chain(part.bytes()).all(|c|c.is_ascii_digit()){
                return Err(format!("Check the USD amount on row {line}."))
            }
            let dollars=whole.parse::<u64>().ok().filter(|n|*n<=999_999_999).ok_or_else(||format!("Check row {line}."))?;
            cents=dollars*100+part.parse::<u64>().unwrap()*if part.len()==1{10}else{1};
            if cents==0{return Err(format!("Use a positive amount on row {line}."))}
        }
        let key=if invoice{title.to_lowercase()}else{format!("{}\n{}",who.to_lowercase(),title.to_lowercase())};
        let item=Item{order:reference.map(cell).unwrap_or("").to_ascii_lowercase(),title:title.into(),client:who.into(),date:day.into(),owner:owner.map(cell).unwrap_or("").into(),closed,cents};
        if result.insert(key,item).is_some(){return Err(format!("Duplicate reference on row {line}."))}
    }
    Ok(result)
}

pub struct Tracker{
    pub kind:Kind,rows:Rows,baseline:Rows,
    pub active:Option<(String,String,u8)>,
    pub pending:Vec<J>,pub lines:Vec<String>,pub summary:String,
    today:String,
}

impl Tracker{
    pub fn detect(sample:&Sample)->Option<Kind>{
        let has=|name:&str|sample.table.columns.iter().any(|c|c.eq_ignore_ascii_case(name));
        if sample.index.is_none() || !has("Status") || !has("Client"){return None}
        if has("Invoice") && has("Due date") && has("Amount"){Some(Kind::Invoice)}
        else if has("Project") && has("Deadline"){Some(Kind::Project)}else{None}
    }
    pub fn new(kind:Kind)->Self{
        Self{kind,rows:Rows::new(),baseline:Rows::new(),active:None,pending:vec![],lines:vec![],summary:String::new(),today:String::new()}
    }
    pub fn load(&mut self,sample:&Sample)->Result<(),String>{
        self.rows=read(sample,self.kind)?;
        Ok(())
    }
    fn counts(&self)->String{
        let overdue=self.lines.iter().filter(|s|s.starts_with("Overdue")).count();
        let today=self.lines.iter().filter(|s|s.starts_with("Today")).count();
        let upcoming=self.lines.len()-overdue-today;
        let mut parts=Vec::new();
        for (n,label) in [(overdue,"overdue"),(today,"due today"),(upcoming,"upcoming")]{
            if n>0{parts.push(format!("{n} {label}"))}
        }
        if parts.is_empty(){"Nothing due".into()}else{parts.join(" · ")}
    }
    pub fn accept(&mut self){
        self.baseline=self.rows.clone();
        self.pending.clear();
        self.summary=self.counts();
    }
    pub fn reset(&mut self){
        self.baseline=self.rows.clone();
        self.pending.clear();
        self.lines.clear();
        self.summary.clear();
        self.today.clear();
    }
    fn evaluate(&mut self,today:&str,end:&str)->Result<(),String>{
        let mut items=vec![];
        let mut pending=vec![];
        for (key,row) in &self.rows{
            if self.kind==Kind::Invoice{
                let old=self.baseline.get(key);
                if old.is_some_and(|v|v.client!=row.client || v.cents!=row.cents){
                    return Err(format!("Check the changed client or amount for {}.",row.title))
                }
                if old.is_some_and(|v|v.closed && !row.closed){return Err(format!("Review the reopened invoice {}.",row.title))}
                if old.is_none() || row.closed && old.is_some_and(|v|!v.closed){
                    pending.push(json!({"client":row.client,"title":row.title,"usd":row.cents as f64/100.,"stage":if row.closed{2}else{0}}));
                }
            }
            if row.closed || row.date.as_str()>end{continue}
            let state=match row.date.as_str().cmp(today){
                std::cmp::Ordering::Less=>"Overdue",std::cmp::Ordering::Equal=>"Today",_=>"Upcoming"
            };
            let detail=if self.kind==Kind::Invoice{format!("USD {}.{:02}",row.cents/100,row.cents%100)}
                else if row.owner.is_empty(){"Unassigned".into()}else{row.owner.clone()};
            items.push((row.date.clone(),format!("{state} · {} · {} · {} · {detail}",row.date,row.title,row.client)));
        }
        items.sort();
        self.lines=items.into_iter().map(|(_,line)|line).collect();
        self.pending=pending;
        self.summary=self.counts();
        if !self.pending.is_empty(){
            let paid=self.pending.iter().filter(|v|v["stage"]==2).count();
            self.summary.push_str(&format!(" · {} to review ({paid} marked paid)",self.pending.len()));
        }
        self.today=today.into();
        Ok(())
    }
    pub fn check(&mut self,db:&Store,changed:bool)->Result<Option<String>,String>{
        let Some((owner,token,days))=self.active.clone() else{return Ok(None)};
        if db.alert_owner().map_err(|e|e.message)?!=owner{return Err("The approving owner changed.".into())}
        let (today,end)=db.alert_window(days).map_err(|e|e.message)?;
        if !changed && today==self.today{return Ok(None)}
        let previous=(self.lines.clone(),self.pending.clone());
        let first=self.today.is_empty();
        self.evaluate(&today,&end)?;
        if !first && previous.0==self.lines && previous.1==self.pending{return Ok(None)}
        db.log_alert(&token,&owner,&self.summary).map_err(|e|e.message)?;
        Ok(Some(self.summary.clone()))
    }
}

#[test]
fn dates_and_payment_transitions(){
    assert!(date_ok("2028-02-29"));
    for s in ["2027-02-29","2026-13-01","2026-00-00","2026-04-31","tomorrow"]{assert!(!date_ok(s))}
    let path=|name:&str|std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo").join(name);
    let scan=|name:&str|medium_store::stream::scan(&path(name),||false).unwrap();
    let mut t=Tracker::new(Kind::Invoice);
    t.load(&scan("invoices.csv")).unwrap();
    t.reset();
    t.evaluate("2026-12-14","2026-12-21").unwrap();
    assert_eq!(t.lines.len(),1);
    assert!(t.pending.is_empty());
    t.load(&scan("invoices-updated.csv")).unwrap();
    t.evaluate("2026-12-14","2026-12-21").unwrap();
    assert_eq!(t.pending.len(),2);
    assert_eq!(t.pending[0]["stage"],2);
    assert_eq!(t.lines.len(),1);
    assert!(t.lines[0].contains("Harbor"));
    assert_eq!(t.summary,"1 upcoming · 2 to review (1 marked paid)");
    t.rows.get_mut("inv-102").unwrap().cents+=1;
    assert!(t.evaluate("2026-12-14","2026-12-21").is_err());
    let mut p=Tracker::new(Kind::Project);
    p.load(&scan("projects.csv")).unwrap();
    p.evaluate("2027-02-07","2027-02-14").unwrap();
    assert!(p.lines.is_empty());
    p.evaluate("2027-02-08","2027-02-15").unwrap();
    assert_eq!(p.lines.len(),1);
    assert!(p.lines[0].contains("Unassigned"));
}

impl Tracker{
    pub(super) fn overview(&self)->impl Iterator<Item=(&str,&str,&str,bool,u64,bool,&str)>{
        self.rows.values().map(|r|(r.title.as_str(),r.client.as_str(),r.order.as_str(),r.closed,r.cents,r.owner.is_empty(),r.date.as_str()))
    }
}
