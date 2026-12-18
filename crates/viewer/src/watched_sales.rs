// Compare stable order references using raw cells, before numeric coercion.
use medium_store::stream::Sample;
use serde_json::{json,Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Sales {
    valid:bool,
    baseline: Option<Snapshot>,
    current: Option<Snapshot>,
    pub pending: Vec<Value>,
    pub status: String,
}

struct Snapshot {
    orders: BTreeMap<String,Value>,
    won: u64,
}

fn read(sample:&Sample)->Result<Snapshot,()> {
    let mut orders=BTreeMap::new();
    let mut won=0;
    if sample.table.total>100 || sample.raw.len()!=sample.table.total || sample.width>24{return Err(())}
    let col=|name:&str|{
        let mut matches=sample.table.columns.iter().enumerate().filter(|(_,c)|c.eq_ignore_ascii_case(name));
        let index=matches.next().ok_or(())?.0;
        if matches.next().is_some(){return Err(())}
        Ok(index)
    };
    let [id,client,amount,state]=[col("order")?,col("client")?,col("revenue")?,col("stage")?];
    for row in &sample.raw {
        let get=|i:usize|row.get(i).map(|s|s.trim()).filter(|s|!s.is_empty() && !s.chars().any(char::is_control)).ok_or(());
        let order=get(id)?;
        let who=get(client)?;
        if order.len()>40 || !order.bytes().all(|b|b.is_ascii_alphanumeric() || b"-_".contains(&b)) || who.chars().count()>64{return Err(())}
        let price=get(amount)?;
        let (whole,frac)=price.split_once('.').unwrap_or((price,""));
        if whole.is_empty() || frac.len()>2 || !whole.bytes().chain(frac.bytes()).all(|b|b.is_ascii_digit()){return Err(())}
        let usd=price.parse::<f64>().map_err(|_|())?;
        if !(0.01..=999_999_999.99).contains(&usd){return Err(())}
        let stage=match get(state)?.to_ascii_lowercase().as_str(){
            "new"|"proposal"|"proposed"=>0,"contacted"|"negotiating"=>1,"won"=>2,"lost"=>3,_=>return Err(())
        };
        if stage==2{won+=(usd*100.).round() as u64;}
        let value=json!({"title":format!("Order {order}"),"client":who,"usd":usd,"stage":stage});
        if orders.insert(order.to_ascii_lowercase(),value).is_some(){return Err(())}
    }
    Ok(Snapshot{orders,won})
}

impl Sales{
    pub fn update(&mut self,sample:&Sample,first:bool){
        self.pending.clear();
        self.current=None;
        self.valid=false;
        if sample.index.is_none() || !["Order","Client","Revenue","Stage"].iter().all(|key|
            sample.table.columns.iter().any(|c|c.eq_ignore_ascii_case(key))){return}
        let Ok(now)=read(sample) else{
            self.status="Check order IDs, stages and USD amounts (100 rows max).".into();
            return
        };
        self.valid=true;
        if first{self.baseline=Some(now);self.status="Watching for new orders".into();return}
        let Some(old)=&self.baseline else{self.status="Restart Watch to compare orders.".into();return};
        self.pending=now.orders.iter().filter(|(id,_)|!old.orders.contains_key(*id)).map(|(_,v)|v.clone()).collect();
        self.status=format!("Won USD {:.2} → {:.2} · {} new",old.won as f64/100.,now.won as f64/100.,self.pending.len());
        self.current=Some(now);
    }
    pub fn accept(&mut self){
        self.baseline=self.current.take();
        self.pending.clear();
        self.status="Watching for new orders".into();
    }
}

#[test]
fn orders_use_raw_ids_and_only_new_rows(){
    let path=std::env::temp_dir().join(format!("kit-orders-{}.csv",std::process::id()));
    let mut sales=Sales::default();
    let mut load=|rows:&str,first|{
        std::fs::write(&path,format!("Order,Client,Revenue,Stage\n{rows}")).unwrap();
        sales.update(&medium_store::stream::scan(&path,||false).unwrap(),first);
        (sales.pending.clone(),sales.status.clone())
    };
    load("001,A,100,Won",true);
    let (new,status)=load("002,B,10,Proposed\n001,A,110,Won",false);
    assert_eq!(new[0]["title"],"Order 002");
    assert_eq!(status,"Won USD 100.00 → 110.00 · 1 new");
    for rows in ["002,B,10,Won\n002,B,10,Won","003,B,10%,Won","004,B,10,Other"]{
        assert!(load(rows,false).0.is_empty());
    }
    assert_eq!(load("002,B,10,Won",false).0.len(),1);
    sales.accept();
    assert!(sales.pending.is_empty());
    std::fs::remove_file(path).unwrap();
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Stage { All, Open, Won }

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Filter {pub stage:Stage,pub minimum:u64}

impl Filter{
    // Match whole sentences. Never silently drop an unknown condition.
    pub fn parse(text:&str)->Option<Self>{
        let lower=text.trim().trim_end_matches('.').to_ascii_lowercase();
        let mut words=lower.split_whitespace();
        if !matches!(words.next()?, "save"|"import"|"add"){return None}
        if words.next()? !="new"{return None}
        let stage=match words.next()?{
            "open"=>Stage::Open,"won"=>Stage::Won,
            "orders"=>Stage::All,_=>return None
        };
        if stage!=Stage::All && words.next()? !="orders"{return None}
        let minimum=match words.collect::<Vec<_>>().as_slice(){
            []=>0,
            ["of","at","least",price]|["at","least",price]=>{
                let amount=price.strip_prefix('$')?;
                if !amount.bytes().all(|c|c.is_ascii_digit()){return None}
                amount.parse::<u64>().ok().filter(|n|*n<=999_999_999)?
            }
            _=>return None
        };
        Some(Self{stage,minimum})
    }

    pub fn description(self)->String{
        let kind=match self.stage{Stage::All=>"all",Stage::Won=>"won",Stage::Open=>"open"};
        format!("Save {kind} new orders worth at least USD {} each.",self.minimum)
    }

    fn matches(self,row:&Value)->bool{
        let stage=row["stage"].as_u64().unwrap_or(99);
        row["usd"].as_f64().is_some_and(|x|x>=self.minimum as f64) &&
            match self.stage{Stage::All=>stage<=3,Stage::Won=>stage==2,Stage::Open=>stage<2}
    }
}

pub struct Rule{
    pub token:String,
    pub filter:Filter,
    pub owner:(String,String),
    seen:std::collections::BTreeSet<String>,
    pub saved:usize,
}

impl Sales{
    pub fn ready(&self)->bool{self.valid && self.baseline.is_some()}

    pub fn enable(&self,filter:Filter,owner:(String,String),token:String)->Option<Rule>{
        if !self.ready(){return None}
        let seen=self.baseline.iter().chain(self.current.iter()).flat_map(|s|s.orders.keys().cloned()).collect();
        Some(Rule{token,filter,owner,seen,saved:0})
    }

    pub fn run(&mut self,rule:&mut Rule,db:&mut medium_store::Store)->Result<usize,String>{
        let current=self.current.as_ref().ok_or("Check the file before restarting.")?;
        if rule.seen.len()+current.orders.len()>1100{return Err("Restart Watch to continue.".into())}
        let selected:Vec<_>=current.orders.iter().filter(|(key,row)|!rule.seen.contains(*key) && rule.filter.matches(row))
            .map(|(key,row)|(key.clone(),row.clone())).collect();
        rule.seen.extend(current.orders.keys().cloned());
        if selected.is_empty(){return Ok(0)}
        let rows:Vec<_>=selected.iter().map(|(_,row)|row.clone()).collect();
        let saved=db.save_watched_orders(&rule.owner,&rule.token,&rows).map_err(|e|e.message)?;
        rule.saved+=saved;
        let baseline=self.baseline.as_mut().unwrap();
        for (id,row) in selected{baseline.orders.insert(id,row);}
        self.pending.retain(|v|!rows.contains(v));
        if self.pending.is_empty(){self.accept();}
        else{self.status=format!("{} saved by rule · {} for review",saved,self.pending.len());}
        Ok(saved)
    }
}

#[test]
fn sentence_requires_exact_conditions(){
    for invalid in ["don't save new orders","Save new orders under $50","Save new orders and email me",
        "Save new won orders at least $3.50","Save new won orders at least €50"]{
        assert!(Filter::parse(invalid).is_none());
    }
    let f=Filter::parse("Save new open orders at least $1800.").unwrap();
    assert!(f.matches(&json!({"stage":0,"usd":1800})));
    assert!(!f.matches(&json!({"stage":1,"usd":1799.99})));
    assert!(!f.matches(&json!({"stage":2,"usd":2000})));
}

impl Sales {
    pub(super) fn overview(&self)->Option<&BTreeMap<String,Value>>{
        if !self.ready(){return None}
        self.current.as_ref().or(self.baseline.as_ref()).map(|s|&s.orders)
    }
}
