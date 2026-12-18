// Explicit mapping keeps identifiers as text, even when a CSV contains only digits.
use super::*;
use std::io::Read;

fn err(msg:impl Into<String>)->Reject{Reject::new("import",msg.into())}

pub(super) struct Table {
    pub name:String,
    headers:Vec<String>,
    rows:Vec<Vec<J>>,
    map:[usize;4],
}

impl Table{
    fn new(name:String,headers:Vec<String>,rows:Vec<Vec<J>>,sale:bool)->Result<Self,Reject>{
        if !(3..=24).contains(&headers.len()) || !(1..=100).contains(&rows.len()) ||
            rows.iter().any(|r|r.len()!=headers.len()){
            return Err(err("Use 3–24 columns and 1–100 complete rows."))
        }
        let keys:Vec<_>=headers.iter().map(|s|s.trim().to_lowercase().replace('_'," ")).collect();
        if keys.iter().any(|s|s.is_empty() || s.len()>80 || s.chars().any(char::is_control) ||
            ["password","secret","token","api key","senha"].iter().any(|t|s.contains(t))) ||
            keys.iter().collect::<std::collections::BTreeSet<_>>().len()!=keys.len(){
            return Err(err("Use unique, named columns and remove any credential fields."))
        }
        let pick=|terms:&[&str],default|keys.iter().position(|s|terms.contains(&s.as_str())).unwrap_or(default);
        let map=[pick(&["customer","client","company","cliente"],0),
            pick(if sale{&["title","deal","next step","opportunity"]}else{&["invoice","invoice number","number","invoice id"]},1),
            pick(&["value","amount","usd","value in usd","amount usd","total"],2),
            pick(&["stage","status"],headers.len())];
        Ok(Self{name,headers,rows,map})
    }
    fn destination(headers:&[String],tab:&'static str)->Result<&'static str,Reject>{
        if tab!="checks"{return Ok(tab)}
        let keys:Vec<_>=headers.iter().map(|s|s.trim().to_lowercase().replace('_'," ")).collect();
        let sales=keys.iter().any(|k|matches!(k.as_str(),"deal"|"opportunity"|"next step"));
        let invoices=keys.iter().any(|k|matches!(k.as_str(),"invoice"|"invoice number"|"invoice id"));
        match (sales,invoices){
            (true,false)=>Ok("sales"),
            (false,true)=>Ok("invoices"),
            _=>Err(err("Choose Sales or Invoices first, then drop this file again."))
        }
    }
    pub fn csv(path:&std::path::Path,tab:&'static str)->Result<(Self,&'static str),Reject>{
        let mut raw=vec![];
        if !path.is_file() || !path.extension().is_some_and(|s|s.eq_ignore_ascii_case("csv")){
            return Err(err("Drop a UTF-8 CSV file with column headers."))
        }
        std::fs::File::open(path).and_then(|f|f.take(1_048_577).read_to_end(&mut raw)).map_err(|_|err("Could not read the CSV."))?;
        if raw.len()>1_048_576{return Err(err("CSV files must be at most 1 MiB."))}
        let mut rdr=csv::ReaderBuilder::new().trim(csv::Trim::All).from_reader(&raw[..]);
        let headers:Vec<String>=rdr.headers().map_err(|_|err("Use UTF-8 column names."))?.iter().map(String::from).collect();
        let mut rows=vec![];
        for r in rdr.records().take(101){
            let record=r.map_err(|_|err("Check CSV quoting, UTF-8 and the column count."))?;
            rows.push(record.iter().map(|s|json!(s)).collect());
        }
        let tab=Self::destination(&headers,tab)?;
        let table=Self::new(path.file_name().unwrap_or_default().to_string_lossy().into(),headers,rows,tab=="sales")?;
        Ok((table,tab))
    }
    pub fn app(nodes:&serde_json::Map<String,J>,sale:bool)->Vec<Self>{
        let mut tables=vec![];
        for (name,n) in nodes{
            if n["kind"]!="state" || n.get("source").is_some() || n["secret"]==true ||
                ["auth","pass","secret","token"].iter().any(|t|name.to_lowercase().contains(t)){continue}
            let Some(data)=n["value"].as_array().filter(|a|a.first()==Some(&json!("list")) && (2..=101).contains(&a.len())) else{continue};
            let Some(first)=data[1].as_array().filter(|r|(4..=25).contains(&r.len())) else{continue};
            let names:Vec<String>=(1..first.len()).map(|i|{
                let col=if name=="data"{nodes.get("cols").and_then(|c|c["value"][i].as_str())}else{None};
                col.or_else(||n["shape"][1][i][0].as_str()).map(str::to_string).unwrap_or_else(||format!("Column {i}"))
            }).collect();
            if data.iter().skip(1).any(|r|r[0]!="list" || r.as_array().is_none_or(|v|v.len()!=first.len() || v.iter().any(|x|x.is_array()||x.is_object()))){continue}
            let rows=data[1..].iter().map(|r|r.as_array().unwrap()[1..].to_vec()).collect();
            if let Ok(t)=Self::new(name.clone(),names,rows,sale){tables.push(t);}
            if tables.len()==12{break}
        }
        tables
    }
    pub fn cycle(&mut self,k:usize){
        if k<4{self.map[k]=(self.map[k]+1)%(self.headers.len()+usize::from(k==3));}
    }
    pub fn example(&self,k:usize)->String{
        let i=self.map[k];
        if i==self.headers.len(){return "No status · start open".into()}
        let v=&self.rows[0][i];
        format!("{}   ·   {}",self.headers[i],v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string()))
    }
    pub fn entries(&self,sale:bool)->Result<J,Reject>{
        if self.map.iter().collect::<std::collections::BTreeSet<_>>().len()!=4{return Err(err("Select a different column for each field."))}
        let [c,t,a,s]=self.map;
        let mut data=vec![json!("list")];
        for (i,r) in self.rows.iter().enumerate(){
            let bad=|msg:&str|err(format!("Row {} · {msg}",i+1));
            let usd=r[a].as_f64().or_else(||r[a].as_str()?.trim().trim_start_matches('$').parse::<f64>().ok())
                .filter(|v|v.is_finite()).ok_or_else(||bad("Use USD with a decimal point and no thousands separator."))?;
            let stage=match r.get(s){
                None=>0,
                Some(v)=>{
                    let raw=v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string()).to_lowercase();
                    match (sale,raw.trim()){
                        (_,"0"|"open")|(true,"new"|"proposal")|(false,"unpaid")=>0,
                        (_,"1")|(true,"contacted"|"negotiating")|(false,"reminded")=>1,
                        (_,"2")|(true,"won")|(false,"paid")=>2,
                        (true,"3"|"lost")=>3,
                        _=>return Err(bad("Unknown status. Check the mapping."))
                    }
                }
            };
            let title=if r[t].is_number(){json!(r[t].to_string())}else{r[t].clone()};
            data.push(json!(["list",r[c],title,usd,stage]));
        }
        Ok(J::Array(data))
    }
}

#[test]
fn generated_table_mapping(){
    let n=json!({"data":{"kind":"state","value":["list",["list","007","Paid","Atlas",99.25]]},
        "cols":{"kind":"state","value":["list","Invoice","Status","Client","USD"]},
        "auth_users":{"kind":"state","value":["list",["list","123","name","test"]]}});
    let tables=Table::app(n.as_object().unwrap(),false);
    assert_eq!(tables.len(),1);
    assert_eq!(tables[0].entries(false).unwrap()[1],json!(["list","Atlas","007",99.25,2]));
}

#[test]
fn linked_review_requires_an_unambiguous_csv_destination(){
    let dest=|column:&str|Table::destination(&["Client".into(),column.into(),"Amount".into()],"checks");
    assert_eq!(dest("Next_step").unwrap(),"sales");
    assert_eq!(dest("Invoice ID").unwrap(),"invoices");
    assert!(dest("Title").is_err());
    assert!(Table::destination(&["Invoice".into(),"Deal".into()],"checks").is_err());
    assert_eq!(Table::destination(&["Title".into()],"sales").unwrap(),"sales");
}
