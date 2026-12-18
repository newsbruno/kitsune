// Read only the last verified, bounded snapshots. No file access while painting.
use super::{Watch,deadlines::Kind,attention::{self,Finding,source}};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Client{
    pub name:String,
    pub won:u64,
    pub unpaid:u64,
    pub projects:usize,
    pub unassigned:usize,
    pub issue:Option<String>,
    pub linked:usize,
    pub orders:usize,
    pub invoices:usize,
}

#[derive(Default)]
pub struct Report{
    pub findings:Vec<Finding>,
    pub clients:Vec<Client>,
    pub won:Option<u64>,pub unpaid:Option<u64>,pub projects:Option<usize>,
    pub checks:usize,pub linked:usize,pub duplicate:bool,
}

pub fn money(cents:u64)->String{
    let mut s=(cents/100).to_string();
    let mut i=s.len();
    while i>3{i-=3;s.insert(i,',');}
    if cents%100==0{format!("${s}")}else{format!("${s}.{:02}",cents%100)}
}

fn client<'a>(map:&'a mut BTreeMap<String,Client>,name:&str)->&'a mut Client{
    map.entry(name.to_lowercase()).or_insert_with(||Client{name:name.to_owned(),..Client::default()})
}

pub fn report(watches:&[Watch])->Report{dated(watches,"")}

pub fn dated(watches:&[Watch],today:&str)->Report{
    let mut out=Report::default();
    let mut clients=BTreeMap::new();
    let sales:Vec<_>=watches.iter().filter_map(|w|w.sales.overview()).collect();
    let sources=|k|watches.iter().filter_map(|w|w.dates.as_ref()).filter(|t|t.kind==k).collect::<Vec<_>>();
    let invoices=sources(Kind::Invoice);
    let projects=sources(Kind::Project);
    out.duplicate=[sales.len(),invoices.len(),projects.len()].into_iter().any(|n|n>1);
    if let [orders]=sales.as_slice(){
        out.won=Some(0);
        for order in orders.values(){
            let c=client(&mut clients,order["client"].as_str().unwrap());
            c.orders+=1;
            if order["stage"]==2{
                let amount=(order["usd"].as_f64().unwrap()*100.).round() as u64;
                c.won+=amount;
                *out.won.as_mut().unwrap()+=amount;
            }
        }
    }
    if let [table]=invoices.as_slice(){
        out.unpaid=Some(0);
        let mut references=BTreeMap::new();
        for (_,_,id,_,_,_,_) in table.overview(){*references.entry(id).or_insert(0)+=1;}
        let invoice_file=source(watches,Some(Kind::Invoice));
        let both=format!("{}  ·  {invoice_file}",source(watches,None));
        for (title,name,id,paid,amount,_,due) in table.overview(){
            let c=client(&mut clients,name);
            c.invoices+=1;
            if !paid{c.unpaid+=amount;*out.unpaid.as_mut().unwrap()+=amount;}
            let mut matched=false;
            if let [orders]=sales.as_slice(){
                let problem=match orders.get(id){
                    _ if id.is_empty()=>Some("no order ID"),
                    _ if references[id]>1=>Some("shared order ID"),
                    None=>Some("order missing"),
                    Some(row) if row["client"].as_str().unwrap().to_lowercase()!=name.to_lowercase()=>Some("client differs"),
                    Some(row) if (row["usd"].as_f64().unwrap()*100.).round() as u64!=amount=>Some("amount differs"),
                    Some(row) if row["stage"]!=2=>Some("order not won"),
                    _=>None,
                };
                if let Some(reason)=problem{
                    c.issue.get_or_insert_with(||format!("{title} · {reason}"));
                    out.checks+=1;
                    out.findings.push(attention::mismatch(name,title,amount,id,reason,orders.get(id),both.clone()));
                    continue
                }else{c.linked+=1;out.linked+=1;matched=true;}
            }
            if !paid && due<today{
                let proof=if matched{format!(" It matches won order {id}.")}else{String::new()};
                out.findings.push(Finding{rank:1,action:serde_json::json!({"action":"remind","client":name,"title":title,"cents":amount}),title:format!("{name} · {} past due",money(amount)),
                    evidence:format!("Invoice {title} was due {due} and is still marked unpaid.{proof}"),
                    impact:format!("{} is included in unpaid invoices. A recent payment may still need to be recorded.",money(amount)),
                    next:"Check for a payment receipt. If the balance is still open, prepare a customer follow-up for review.",
                    sources:if matched{both.clone()}else{invoice_file.clone()}});
            }
        }
        // An absent reference is meaningful only when every invoice has an order ID.
        if let [orders]=sales.as_slice(){
            if !references.is_empty() && !references.contains_key(""){
                for (id,row) in orders.iter().filter(|(id,r)|r["stage"]==2 && !references.contains_key(id.as_str())){
                    let name=row["client"].as_str().unwrap();
                    let amount=money((row["usd"].as_f64().unwrap()*100.).round() as u64);
                    out.findings.push(Finding{rank:2,action:serde_json::json!({"action":"review","client":name,"topic":"Billing check","title":format!("Verify billing for order {id}")}),title:format!("{name} · Check billing for {amount}"),
                        evidence:format!("Won order {id} has no matching order ID in {invoice_file}."),
                        impact:format!("The sale counts toward won sales. These files do not establish whether {amount} has been billed."),
                        next:"Check the billing schedule and other invoice sources. Confirm delivery and billing terms before creating an invoice.",sources:both.clone()});
                }
            }
        }
    }
    if let [table]=projects.as_slice(){
        out.projects=Some(0);
        for (title,name,_,done,_,empty,due) in table.overview(){
            if done{continue}
            let c=client(&mut clients,name);
            c.projects+=1;
            c.unassigned+=usize::from(empty);
            if empty || due<=today{
                let state=if due<today{"past its deadline"}else if due==today{"due today"}else{"unassigned"};
                let owner=if empty{" No owner is listed."}else{""};
                let sales_note=if c.won>0{format!(" The same client name appears on {} of won sales. This is not a verified project link.",money(c.won))}else{String::new()};
                let mut sources=source(watches,Some(Kind::Project));
                if c.won>0{sources.push_str(&format!("  ·  {}",source(watches,None)))}
                out.findings.push(Finding{action:if empty{serde_json::json!({"action":"assign","client":name,"title":title})}
                    else{serde_json::json!({"action":"review","client":name,"topic":"Deadline review","title":format!("Check {name} · {title} deadline")})},rank:if due<=today{1}else{3},title:format!("{name} · Project {state}"),
                    evidence:format!("{title} is open with a deadline of {due}.{owner}"),
                    impact:format!("Delivery needs an accountable owner and a current deadline.{sales_note}"),
                    next:if empty{"Identify the person responsible for delivery and confirm the deadline before updating the project."}
                        else{"Ask the project owner to confirm delivery or propose a revised deadline."},sources});
            }
            *out.projects.as_mut().unwrap()+=1;
        }
    }
    out.findings.sort_by(|a,b|(a.rank,&a.title).cmp(&(b.rank,&b.title)));
    out.clients=clients.into_values().collect();
    out.clients.sort_by_key(|c|(c.issue.is_none(),c.unassigned==0,std::cmp::Reverse(c.unpaid),std::cmp::Reverse(c.linked)));
    out
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::workspace::deadlines::Tracker;
    fn sample(name:&str)->Watch{
        let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo").join(name);
        let sample=medium_store::stream::scan(&path,||false).unwrap();
        let mut w=Watch::new(name.into(),path,true);
        if let Some(kind)=Tracker::detect(&sample){
            let mut tracker=Tracker::new(kind);
            tracker.load(&sample).unwrap();
            w.dates=Some(tracker);
        }else{w.sales.update(&sample,true);}
        w
    }
    #[test]
    fn totals_do_not_double_count_and_links_require_evidence(){
        let mut files=vec![sample("sales.csv"),sample("invoices.csv"),sample("projects.csv")];
        let r=report(&files);
        assert_eq!((r.won,r.unpaid,r.projects),(Some(2364000),Some(1005000),Some(1)));
        assert_eq!((r.linked,r.checks),(4,0));
        assert_eq!(r.clients[0].unassigned,1);
        assert_eq!(money(123456789),"$1,234,567.89");
        files[1]=sample("invoices-updated.csv");
        let r=report(&files);
        assert_eq!(r.unpaid,Some(500000));
        assert_eq!(r.checks,1);
        assert_eq!(r.clients[0].name,"Harbor");
        files[0]=sample("sales-updated.csv");
        assert_eq!(report(&files).checks,1);
        files[0]=sample("projects.csv");
        let r=report(&files);
        assert!(r.duplicate && r.projects.is_none() && r.won.is_none());
    }

    #[test]
    fn proactive_checks_are_scoped_and_clear_when_resolved(){
        let mut files=vec![sample("sales.csv"),sample("invoices.csv"),sample("projects.csv")];
        let findings=dated(&files,"2026-12-14").findings;
        assert_eq!(findings.len(),3);
        assert!(findings[0].title.contains("Cedar"));
        assert!(findings[0].evidence.contains("0007"));
        assert!(findings[1].title.contains("Fieldwork"));
        assert!(findings[1].evidence.contains("0004"));
        let mut state=attention::Attention::default();
        let key=findings[0].key();
        state.replace(findings.clone());
        state.hidden.insert(key.clone());
        assert!(!state.replace(findings));
        assert_eq!(state.count(),2);
        files[1]=sample("invoices-updated.csv");
        assert!(state.replace(dated(&files,"2026-12-14").findings));
        assert!(!state.hidden.contains(&key));
        assert!(state.items.iter().all(|f|!f.title.contains("Cedar")));
        assert!(state.items[0].evidence.contains("order missing"));
        files[0]=sample("sales-updated.csv");
        let mismatches=dated(&files,"2026-12-14").findings;
        assert!(mismatches[0].evidence.contains("Northstar, $1,800, open"));
        files[0]=sample("sales.csv");
        files[1]=sample("invoices.csv");
        state.replace(dated(&files,"2026-12-14").findings);
        assert_eq!(state.count(),3);
        assert!(dated(&files[..1],"2026-12-14").findings.is_empty());
        assert!(dated(&files[1..2],"2026-11-20").findings.is_empty());
        files[2]=sample("invoices-updated.csv");
        assert!(dated(&files,"2026-12-14").findings.is_empty());
    }
}
