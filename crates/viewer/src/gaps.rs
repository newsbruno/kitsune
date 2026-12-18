// Only consider complete tables with a single unambiguous ID column.
// A blank is an observation. The person decides whether the field is required.
use std::collections::BTreeSet;

#[derive(Clone)]
pub(super) struct Gap {
    pub key:String,
    pub field:String,
    pub ids:Vec<String>,
    pub filled:BTreeSet<String>,
    pub returning:bool,
    pub total:usize,
}

impl Gap {
    pub fn compare<'a>(&'a self, tracked:impl Iterator<Item=(&'a str,bool)>)
        -> (usize,Vec<(&'a str,&'static str)>) {
        let mut known:std::collections::BTreeMap<_,_>=tracked
            .map(|(id,approved)|(id.trim().to_lowercase(),(id,approved))).collect();
        let mut changes=Vec::new();
        let mut retained=Vec::new();
        for id in &self.ids {
            match known.remove(&id.to_lowercase()){
                None=>changes.push((id.as_str(),"Blank · add to workflow")),
                Some((_,true))=>retained.push((id.as_str(),"Blank · approval kept")),
                Some((_,false))=>retained.push((id.as_str(),"Blank · still open")),
            }
        }
        let added=changes.len();
        for (key,(id,approved)) in known {
            match (self.filled.contains(&key),approved){
                (true,false)=>changes.push((id,"Filled · needs evidence review")),
                (true,true)=>retained.push((id,"Filled · approval kept")),
                (false,true)=>retained.push((id,"Absent from file · approval kept")),
                (false,false)=>retained.push((id,"Absent from file · still open")),
            }
        }
        changes.extend(retained);
        (added,changes)
    }

    pub fn summary(&self)->String{
        if self.returning {
            return format!("{} · {} blank of {} · Compare with workflow",self.field,self.ids.len(),self.total)
        }
        format!("{} is blank in {} of {} rows. Track these items?",self.field,self.ids.len(),self.total)
    }
}

pub(super) fn detect(rows:&[Vec<String>],total:usize,rules:&[(String,String)])->Vec<Gap>{
    let Some((header,data))=rows.split_first() else{return vec![]};
    if total!=data.len() || !(4..=400).contains(&total) || header.len()>24 ||
        data.iter().any(|r|r.len()!=header.len()){return vec![]}
    let mut headers=BTreeSet::new();
    let mut keys=vec![];
    for (i,h) in header.iter().enumerate(){
        let name=h.trim().to_lowercase().replace(['_','-']," ");
        if !headers.insert(name.clone()) || h.chars().any(char::is_control){return vec![]}
        if matches!(name.split_whitespace().last(),Some("id"|"number"|"code"|"no"|"ref"|"reference"|"número"|"código")){
            let mut seen=BTreeSet::new();
            if h.chars().count()<=24 && data.iter().all(|r|{
                let v=r[i].trim();
                !v.is_empty() && v.chars().count()<=64 && !v.chars().any(char::is_control) && seen.insert(v.to_lowercase())
            }){keys.push(i);}
        }
    }
    let [key]=keys.as_slice() else{return vec![]};
    let mut result=vec![];
    for (i,h) in header.iter().enumerate(){
        if i==*key || h.chars().count()>32 || h.starts_with("Column ") || h.trim().is_empty(){continue}
        let ids:Vec<_>=data.iter().filter(|r|r[i].trim().is_empty()).map(|r|r[*key].trim().to_owned()).collect();
        let key_name=header[*key].trim();
        let field=h.trim();
        let returning=rules.iter().any(|(k,f)|k==&key_name.to_lowercase() && f==&field.to_lowercase());
        if returning || (ids.len()>=2 && total-ids.len()>=2){
            let filled=data.iter().filter(|r|!r[i].trim().is_empty())
                .map(|r|r[*key].trim().to_lowercase()).collect();
            result.push(Gap{key:key_name.into(),field:field.into(),ids,total,filled,returning});
        }
    }
    result.sort_by_key(|g|std::cmp::Reverse((g.returning,g.ids.len())));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_tables_and_distinct_ids(){
        let rows=vec![vec!["Crate ID","Seal","Inspector"],vec!["001","","A"],vec!["002","OK","B"],vec!["003"," ",""],vec!["004","OK",""]];
        let mut table=rows.iter().map(|r|r.iter().map(|v|v.to_string()).collect()).collect::<Vec<Vec<_>>>();
        let found=detect(&table,4,&[]);
        assert_eq!(found.len(),2);
        assert_eq!(found[0].ids,["001","003"]);
        assert!(detect(&table,401,&[]).is_empty());
        table[4][0]="001".into();
        assert!(detect(&table,4,&[]).is_empty());
    }

    #[test]
    fn reject_ambiguous_identifiers_and_optional_single_blanks(){
        let mut rows="Lab ID,Test ID,Result\nA,1,\nB,2,\nC,3,ok\nD,4,ok".lines()
            .map(|l|l.split(',').map(String::from).collect()).collect::<Vec<Vec<String>>>();
        assert!(detect(&rows,4,&[]).is_empty());
        rows[0][1]="Test".into();
        rows[1][2]="ok".into();
        assert!(detect(&rows,4,&[]).is_empty());
        let rules=[("lab id".into(),"result".into())];
        let found=detect(&rows,4,&rules);
        assert_eq!(found[0].ids,["B"]);
        assert!(found[0].filled.contains("a"));
        let (added,items)=found[0].compare([("a",false),("E",true),("F",false)].into_iter());
        assert_eq!(added,1);
        assert_eq!(items,[("B","Blank · add to workflow"),("a","Filled · needs evidence review"),
            ("E","Absent from file · approval kept"),("F","Absent from file · still open")]);
        rows[2][2]="ok".into();
        assert!(detect(&rows,4,&rules)[0].ids.is_empty());
    }
}
