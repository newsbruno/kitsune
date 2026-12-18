//! Local read-only analysis. Every claim stays tied to the input file(s).
use crate::{links::{Link,stamp},stream};
use medium_kernel::date;
use std::collections::{BTreeMap,BTreeSet};
use std::sync::atomic::{AtomicBool,Ordering};

#[derive(Default)]
pub struct Report {
    pub sources:Vec<Source>,
    pub findings:Vec<Finding>,
    pub metrics:Vec<Metric>,
    pub sample:bool,
    pub omitted:usize,
    pub omitted_findings:usize,
    pub date:String,
}
pub struct Source {
    pub name:String,
    pub role:String,
    pub coverage:String,
    pub usable:bool,
    pub partial:bool,
}
pub struct Metric {
    pub label:String,
    pub value:String,
    pub source:usize,
    pub proof:String,
}
pub struct Finding {
    pub title:String,
    pub proof:String,
    pub action:String,
    pub sources:Vec<usize>,
    pub priority:u8,
}
struct Input {
    name:String, cols:Vec<String>, rows:Vec<Vec<String>>, total:usize,
    note:String, error:String, detail:String, partial:bool,
}
impl Input {
    fn empty(name:String)->Self{
        Self{name,cols:vec![],rows:vec![],total:0,note:String::new(),error:String::new(),detail:String::new(),partial:false}
    }
    fn col(&self,aliases:&str)->Option<usize>{
        self.cols.iter().position(|k|aliases.split('|').any(|v|v==k))
    }
}
fn norm(s:&str)->String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
fn key(s:&str)->String{
    norm(s).replace([' ','_','-'],"").replace(['á','ã','â'],"a").replace(['ê','é'],"e").replace('í',"i").replace(['ó','õ'],"o").replace('ç',"c")
}
fn get(r:&[String],i:Option<usize>)->&str{
    i.and_then(|n|r.get(n)).map_or("",|s|s.trim())
}
fn compact(s:&str)->String{
    let text=s.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count()<=110{return text}
    let start:String=text.chars().take(110).collect();
    format!("{}…",start.rsplit_once(' ').map_or(start.as_str(),|p|p.0))
}
fn mentions(line:&str,name:&str)->bool{
    let words=|s:&str|norm(s).split(|c:char|!c.is_alphanumeric()).filter(|s|!s.is_empty()).collect::<Vec<_>>().join(" ");
    let needle=words(name);
    !needle.is_empty() && format!(" {} ",words(line)).contains(&format!(" {needle} "))
}
const CLIENT:&str="client|customer|cliente|account|customername|clientname|nomecliente";
const OWNER:&str="owner|manager|responsavel|vendedor|accountowner|assignee";
const STATUS:&str="stage|status|etapa|situacao|paymentstatus|fase";
const AMOUNT:&str="amount|revenue|total|valor|receita|value|montante|valortotal";
const INVOICE:&str="invoice|invoiceid|invoicenumber|fatura|notafiscal";
const ORDER:&str="order|orderid|deal|dealid|pedido|negocio|oportunidade";
const PROJECT:&str="project|task|projeto|tarefa";
const DUE:&str="due|duedate|deadline|vencimento|prazo|datadevencimento";

fn input(l:&Link,stop:&AtomicBool)->Input{
    let p=&l.path;
    let mut t=Input::empty(p.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let cancelled=||stop.load(Ordering::Relaxed);
    let ext=p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if stamp(p).is_empty(){t.error="Original unavailable. Reconnect it in Files.".into();}
    else if l.stamp!=stamp(p){t.error="Source changed. Preview it and choose Keep in Files again.".into();}
    else if stream::supported(p){
        match stream::scan(p,cancelled){
            Ok(s)=>{
                t.cols=s.table.columns.iter().map(|c|key(c)).collect();
                t.rows=s.raw;
                t.total=s.table.total;
                t.partial=t.rows.len()<t.total || s.width>24 || t.rows.iter().flatten().any(|v|v.chars().count()>=200);
                if let Some(sheet)=s.sheet{t.detail=format!(" · first sheet {sheet}");}
            }
            Err(e)=>t.error=e,
        }
    }else if matches!(ext.as_str(),"md"|"txt"|"markdown"|"docx"|"doc"|"pdf"|"rtf"|"odt"){
        match crate::extra::extract_cancel(p,cancelled){
            Ok((s,_))=>{t.partial=s.chars().count()>16000;t.note=s.chars().take(16000).collect();}
            Err(e)=>t.error=e,
        }
    }else{t.error="Use CSV, TSV, XLSX or a readable document.".into();}
    if stamp(p)!=l.stamp{t.error="Source changed. Preview it and choose Keep in Files again.".into();}
    t
}

pub fn analyze(links:&[Link],stop:&AtomicBool)->Report{
    let mut inputs=vec![];
    for l in links.iter().take(8){
        if stop.load(Ordering::Relaxed){return Report::default()}
        inputs.push(input(l,stop));
    }
    let mut report=review(&inputs,date::today());
    report.omitted=links.len().saturating_sub(8);
    report
}

pub fn example()->Report{
    let mut inputs=vec![];
    for (name,body) in [
        ("sales.csv",include_str!("../../../demo/sales.csv")),
        ("customers.csv",include_str!("../../../demo/customers.csv")),
        ("invoices.csv",include_str!("../../../demo/invoices.csv")),
        ("projects.csv",include_str!("../../../demo/projects.csv")),
    ]{
        let mut t=Input::empty(name.into());
        let mut r=csv::Reader::from_reader(body.as_bytes());
        t.cols=r.headers().unwrap().iter().map(key).collect();
        t.rows=r.records().map(|r|r.unwrap().iter().map(String::from).collect()).collect();
        t.total=t.rows.len();
        inputs.push(t);
    }
    let mut notes=Input::empty("sales-notes.md".into());
    notes.note=include_str!("../../../demo/sales-notes.md").into();
    inputs.push(notes);
    let mut report=review(&inputs,date::days_of(2026,12,14));
    report.sample=true;
    report
}

// Amounts are fixed-point. Ambiguous separators and mixed units suppress sums.
fn amount(s:&str)->Option<(i64,String)>{
    let s=s.trim();
    let currency=["R$","BRL","USD","EUR","$","€","£"].into_iter().find(|p|s.starts_with(p)).unwrap_or("");
    let s=s[currency.len()..].trim();
    if s.ends_with(['.',',']){return None}
    let (whole,decimal)=s.split_once(['.',',']).unwrap_or((s,""));
    if whole.is_empty() || !whole.bytes().all(|c|c.is_ascii_digit()) || decimal.len()>2 || !decimal.bytes().all(|c|c.is_ascii_digit()){return None}
    let n=whole.parse::<i64>().ok()?.checked_mul(100)?;
    let fraction=if decimal.is_empty(){0}else{decimal.parse::<i64>().ok()?*if decimal.len()==1{10}else{1}};
    Some((n.checked_add(fraction)?,currency.to_owned()))
}
fn display(n:i64,unit:&str)->String{
    let mut s=String::new();
    let whole=(n/100).to_string();
    for (i,c) in whole.chars().enumerate(){
        if i>0 && (whole.len()-i)%3==0{s.push(',')}
        s.push(c);
    }
    if n%100!=0{s+=&format!(".{:02}",n%100)}
    if unit.is_empty(){s}else{format!("{unit} {s}")}
}
fn metric(t:&Input,i:usize,label:&str,selected:&[usize],unique:bool)->Metric{
    let mut sum=0i64;
    let mut unit=None;
    let mut valid=unique && !t.partial;
    for &r in selected{
        let row=&t.rows[r];
        let Some((n,prefix))=amount(get(row,t.col(AMOUNT))) else{valid=false;break};
        let code=get(row,t.col("currency|moeda"));
        if !code.is_empty() && !prefix.is_empty() && prefix!=code{valid=false;break}
        let u=if code.is_empty(){prefix}else{code.to_string()};
        if unit.as_ref().is_some_and(|a|*a!=u){valid=false;break}
        unit=Some(u);
        let Some(v)=sum.checked_add(n) else{valid=false;break};
        sum=v;
    }
    let count=selected.len();
    let rows=selected.iter().take(10).map(|n|(n+2).to_string()).collect::<Vec<_>>().join(", ");
    let proof=format!("{count} records · rows {rows}{}",if count>10{" …"}else{""});
    let value=if valid{display(sum,unit.as_deref().unwrap_or(""))}else{format!("{count} records")};
    Metric{source:i,label:label.into(),value,proof:if valid{proof}else{format!("{proof} · total withheld, check coverage, IDs and amounts")}}
}
fn role(t:&Input)->&'static str{
    if !t.error.is_empty(){return "Skipped"}
    if !t.note.is_empty(){return "Document"}
    if t.col(INVOICE).is_some(){return "Invoices"}
    if t.col(PROJECT).is_some(){return "Projects"}
    if t.col(ORDER).is_some() || t.col("stage|etapa|fase").is_some() && t.col(AMOUNT).is_some() && t.col(CLIENT).is_some(){return "Sales"}
    if t.col(CLIENT).is_some() && t.col(OWNER).is_some(){return "Customers"}
    "Unclassified"
}
fn add(r:&mut Report,priority:u8,title:String,proof:String,action:&str,sources:Vec<usize>){
    if r.findings.len()<160{
        r.findings.push(Finding{title,proof,action:action.into(),sources,priority});
    }else{r.omitted_findings+=1;}
}
fn review(files:&[Input],today:i64)->Report{
    let mut r=Report{date:date::iso(today),..Default::default()};
    let mut accounts:BTreeMap<String,Vec<(usize,usize,String,String)>>=BTreeMap::new();
    let mut directories=vec![];
    let mut invoice_files=vec![];
    let mut invoice_ids=BTreeSet::new();
    for (i,t) in files.iter().enumerate(){
        let category=role(t);
        let coverage=if !t.error.is_empty(){t.error.clone()}else if !t.note.is_empty(){
            format!("{} characters checked",t.note.chars().count())
        }else{format!("{} of {} records · {} columns{}",t.rows.len(),t.total,t.cols.len(),t.detail)};
        r.sources.push(Source{name:t.name.clone(),role:category.into(),coverage,usable:t.error.is_empty(),partial:t.partial});
        if category=="Invoices" {
            if let Some(id)=t.col(ORDER){
                invoice_files.push(i);
                for row in &t.rows{
                    let k=get(row,Some(id));
                    if !k.is_empty(){invoice_ids.insert(k);}
                }
            }
        }
        if category!="Customers"{continue}
        directories.push(i);
        for (n,row) in t.rows.iter().enumerate(){
            let client=get(row,t.col(CLIENT));
            if client.is_empty(){continue}
            accounts.entry(norm(client)).or_default().push((i,n+2,client.into(),get(row,t.col(OWNER)).into()));
        }
    }
    for entries in accounts.values(){
        let name=&entries[0].2;
        let owners=entries.iter().filter(|e|!e.3.is_empty()).map(|e|norm(&e.3)).collect::<BTreeSet<_>>();
        if entries.len()==1 && !owners.is_empty(){continue}
        let (reason,action)=if owners.len()>1{("conflicting owners","Confirm one account owner before assigning work.")}
            else if owners.is_empty(){("missing owner","Choose an owner for this account.")}
            else{("repeated customer","Check whether these entries describe the same customer.")};
        let mut sources:Vec<_>=entries.iter().map(|e|e.0).collect::<BTreeSet<_>>().into_iter().collect();
        let mut proof=entries.iter().take(4).map(|e|format!("{} row {} · {}",files[e.0].name,e.1,if e.3.is_empty(){"blank"}else{&e.3})).collect::<Vec<_>>().join(" / ");
        for (i,t) in files.iter().enumerate().filter(|(_,f)|role(f)=="Document"){
            if let Some((line,excerpt))=t.note.lines().enumerate().find(|(_,l)|mentions(l,name)){
                sources.push(i);
                proof+=&format!(" / {} line {} · {}",t.name,line+1,compact(excerpt));
                break
            }
        }
        add(&mut r,1,format!("{name} · {reason}"),proof,action,sources);
    }
    for (i,t) in files.iter().enumerate(){
        let category=role(t);
        if !matches!(category,"Sales"|"Invoices"|"Projects"){continue}
        let mut ids=BTreeMap::new();
        let mut unique=true;
        let mut won=vec![];
        let mut pending=vec![];
        let mut overdue=vec![];
        let mut unknown=0;
        let idcol=t.col(if category=="Sales"{ORDER}else if category=="Invoices"{INVOICE}else{PROJECT});
        let clientcol=t.col(CLIENT);
        let stagecol=t.col(STATUS);
        let duecol=t.col(DUE);
        let ownercol=t.col(OWNER);
        for (n,row) in t.rows.iter().enumerate(){
            let client=get(row,clientcol);
            let id=get(row,idcol);
            let stage=key(get(row,stagecol));
            let where_=format!("{} row {}",t.name,n+2);
            let subject=if client.is_empty(){id}else{client};
            if idcol.is_some() && category!="Projects"{
                if id.is_empty(){unique=false;}
                else if let Some(prev)=ids.insert(id,n+2){
                    unique=false;
                    add(&mut r,1,format!("Repeated reference {id}"),format!("{} rows {prev} and {}",t.name,n+2),"Check for duplicate entries before adding amounts.",vec![i]);
                }
            }
            if !directories.is_empty() && clientcol.is_some() && !accounts.contains_key(&norm(client)){
                let mut sources=vec![i];sources.extend(&directories);
                let title=if client.is_empty(){format!("Missing customer · {id}")}else{format!("{client} · no customer match")};
                add(&mut r,2,title,format!("{where_} · {id} has no exact name match in the reviewed customer rows."),"Check spelling and account IDs before adding a customer.",sources);
            }
            let due=get(row,duecol);
            let late=date::parse(due).filter(|d|date::iso(*d)==due).is_some_and(|d|d<today);
            match category{
                "Sales"=>match stage.as_str(){
                    "won"|"closedwon"|"ganho"|"ganha"|"vendido"=>won.push(n),
                    "proposed"|"proposal"|"open"|"proposta"|"aberto"|"negociacao"=>pending.push(n),
                    "lost"|"closedlost"|"perdido"|"perdida"=>(),
                    _=>unknown+=1,
                },
                "Invoices" if matches!(stage.as_str(),"open"|"unpaid"|"overdue"|"pending"|"aberta"|"pendente"|"vencida"|"naopago"|"naopaga")=>{
                    if late{
                        overdue.push(n);
                        add(&mut r,0,format!("{subject} · invoice {id} is past due"),format!("{where_} · due {due} · marked {}",get(row,stagecol)),"Check payment history before preparing a reminder.",vec![i]);
                    }else if !date::parse(due).is_some_and(|d|date::iso(d)==due){unknown+=1;}
                }
                "Projects" if !matches!(stage.as_str(),"done"|"completed"|"cancelled"|"canceled"|"concluido"|"concluida"|"cancelado")=>{
                    if get(row,ownercol).is_empty() || late{
                        let issue=if late{"deadline passed"}else{"no owner listed"};
                        add(&mut r,2,format!("{id} · {issue}"),format!("{where_} · {client} · {}",get(row,stagecol)),"Confirm the owner and next delivery date.",vec![i]);
                    }
                }
                "Invoices" if !matches!(stage.as_str(),"paid"|"pago"|"paga"|"cancelled"|"void"|"cancelada")=>unknown+=1,
                _=>{}
            }
        }
        if !invoice_files.is_empty() && !won.is_empty() && idcol.is_some() && unique {
            let mut missing=vec![];
            for &idx in &won{
                let order=get(&t.rows[idx],idcol);
                if !invoice_ids.contains(order){
                    missing.push(format!("{} · order {order} (row {})",get(&t.rows[idx],clientcol),idx+2));
                }
            }
            if !missing.is_empty(){
                let mut sources=vec![i];sources.extend(&invoice_files);
                let checked=invoice_files.iter().map(|&i|files[i].name.as_str()).collect::<Vec<_>>().join(", ");
                let title=if missing.len()==1{"One won order has no invoice match".into()}else{format!("{} won orders have no invoice match",missing.len())};
                let proof=format!("{} · {}. {} of {} won order IDs appear in the reviewed rows of {checked}.",t.name,missing.iter().take(3).cloned().collect::<Vec<_>>().join(", "),won.len()-missing.len(),won.len());
                add(&mut r,2,title,proof,"Check billing dates and file coverage before creating an invoice.",sources);
            }
        }
        for (label,rows) in [("Won sales",&won),("Open pipeline",&pending),("Past due",&overdue)]{
            if !rows.is_empty(){r.metrics.push(metric(t,i,label,rows,unique))}
        }
        if unknown>0{
            add(&mut r,2,format!("{unknown} records need classification"),format!("{} · missing or unrecognized status or due date.",t.name),"Check stages and use YYYY-MM-DD for due dates.",vec![i]);
        }
        if !pending.is_empty(){
            let names=pending.iter().take(4).map(|n|format!("{} (row {})",get(&t.rows[*n],clientcol),n+2)).collect::<Vec<_>>().join(", ");
            add(&mut r,3,format!("{} open sales to review",pending.len()),format!("{} · {names}",t.name),"Review the next contact date for each open deal.",vec![i]);
        }
    }
    r.findings.sort_by_key(|f|f.priority);
    r
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn sample_separates_sales_from_receivables_and_shows_proof(){
        let report=example();
        let values=report.metrics.iter().map(|m|m.value.as_str()).collect::<Vec<_>>();
        assert_eq!(values,["23,640","7,750","6,250"]);
        assert_eq!(report.findings.len(),6);
        let gap=report.findings.iter().find(|f|f.title.contains("no invoice match")).unwrap();
        assert!(gap.proof.contains("Fieldwork") && gap.proof.contains("4 of 5"));
        assert!(report.findings[0].title.contains("INV-102"));
        let conflict=report.findings.iter().find(|f|f.title.contains("conflicting")).unwrap();
        for value in ["Lee","Morgan","row 8","row 9","sales-notes.md"]{assert!(conflict.proof.contains(value),"{value}")}
        assert!(report.findings.iter().any(|f|f.title.contains("Oak Works")));
    }

    #[test]
    fn ambiguous_amounts_or_repeated_ids_suppress_totals(){
        let mut t=Input::empty("sales.csv".into());
        t.cols=vec!["pedido".into(),"etapa".into(),"valor".into()];
        t.rows=vec![vec!["01".into(),"Ganho".into(),"R$ 20,30".into()],vec!["02".into(),"Ganho".into(),"R$ 10".into()]];
        let check=|t:&Input|review(std::slice::from_ref(t),0).metrics[0].value.clone();
        assert_eq!(check(&t),"R$ 30.30");
        for bad in ["","USD 30","12.345","1,23.4","-1","1e8"]{
            t.rows[1][2]=bad.into();
            assert_eq!(check(&t),"2 records");
        }
        t.rows[1]=t.rows[0].clone();
        assert_eq!(check(&t),"2 records");
    }

    #[test]
    fn stale_or_missing_links_cannot_authorize_a_read(){
        let l=Link{path:"/missing-kitsune-fixture.csv".into(),stamp:"1".into(),columns:vec![],summary:String::new()};
        let r=analyze(&[l],&AtomicBool::new(false));
        assert!(!r.sources[0].usable && r.metrics.is_empty() && r.findings.is_empty());
    }
}
