use super::*;
use std::fs::File;
use std::io::{Read,Seek,SeekFrom};
use std::os::unix::fs::OpenOptionsExt;

// Each subprocess gets an independent, anonymous report. Closing the last
// handle releases it even when a request is cancelled.
pub(super) fn capture(cmd:&mut std::process::Command)->std::io::Result<File>{
    let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path=std::env::temp_dir().join(format!("kitsune-{}-{stamp}",std::process::id()));
    let f=File::options().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    std::fs::remove_file(path)?;
    cmd.env("KITSUNE_REPORT","1").stdout(f.try_clone()?).stderr(f.try_clone()?);
    Ok(f)
}
pub(super) fn parse(mut file:File)->Option<J>{
    let n=file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(n.saturating_sub(1024*1024))).ok()?;
    let mut buf=Vec::new();
    file.read_to_end(&mut buf).ok()?;
    buf.split(|c|*c==b'\n').rev().find_map(|l|serde_json::from_slice::<J>(l).ok().filter(|j|j.is_object()))
}

impl App {
    pub(super) fn show_result(&mut self,r:&J,destination:&str,source:&str){
        self.poll();
        let target=r["space"].as_str().unwrap_or(destination);
        let Some(nodes)=self.world.spaces.get(target) else {self.say("Work finished. Open the app to review it.");return};
        let title:String=r["title"].as_str().map(str::to_owned).unwrap_or_else(||self.dest_name(target)).chars().take(50).collect();
        let mut tips=vec![];
        let mut summary=match r["mode"].as_str(){
            Some("file")=>{
                let rows=r["rows"].as_u64().unwrap_or_default();
                let stored=rows.min(medium_store::table::ROWS as u64);
                let cols=r["columns"].as_array().map_or(0,Vec::len);
                let key=r["columns"][0].as_str().unwrap_or("the first column");
                tips.push(format!("Search for a value from {key} to narrow the table."));
                tips.push("Select a row to see its details.".into());
                let count=if stored<rows{format!("the first {stored} of {rows}")}else{stored.to_string()};
                format!("{title} imported {count} rows and {cols} columns.")
            },
            Some("crew")=>{
                let screens=r["screens"].as_u64().unwrap_or(1);
                let missing=r["unbuilt"].as_array().map_or(0,Vec::len);
                let problems=r["problems"].as_u64().unwrap_or_default();
                let needs=r["needs_missing"].as_array().map_or(0,Vec::len);
                let mut text=format!("{title} has {screens} screen{}.",if screens==1{""}else{"s"});
                if missing+needs>0 || problems>0 {
                    text+=&format!(" Review needed. {missing} unfinished sections, {needs} unmet requests, {problems} issues.");
                    tips.push("Check the unfinished work before using real data.".into());
                }
                text
            },
            Some("edit")=>format!("{title} was updated. {} parts changed, {} added and {} removed.",r["changed"],r["added"],r["removed"]),
            Some("app_file")=>format!("Opened {title} from your file."),
            _=>"The request finished.".to_owned(),
        };
        if tips.is_empty(){
            let fields=nodes.as_object().into_iter().flat_map(|n|n.values()).filter(|v|v.get("edit").is_some()).count();
            if fields>0{tips.push("Try a sample entry and check that the displayed result changes.".into());}
            else{tips.push("Try the main action with a sample record and check the result.".into());}
        }
        self.refresh_side_tables();
        if let Some(guide)=self.suggestions.iter().find(|s|s.space==target && s.author=="guide")
            .and_then(|s|s.shape.as_ref()).and_then(|v|v["steps"][0].as_str().or_else(||v["text"].as_str())){
            tips.push(guide.chars().take(108).collect());
        }else{tips.push("Use the prompt below to describe the next change you want.".into());}
        summary.truncate(summary.char_indices().nth(218).map_or(summary.len(),|v|v.0));
        self.store.retire_suggestions("result",target);
        let Ok(id)=self.store.suggest("result",target,None,&json!({"text":summary,"steps":tips,"input":"What should change next?"})) else {self.say(summary);return};
        self.refresh_side_tables();
        if self.space!=target && self.space==source && self.asking.is_none() && self.desk.is_none() && self.editing.is_none(){
            self.tween=None;
            self.arrive(target.to_owned());
        }
        self.sug_at=self.suggestions.iter().filter(|s|s.space==target).position(|s|s.id==id).unwrap_or(0);
        self.finished.insert(target.to_owned(),self.stream.iter().map(|r|r.0).max().unwrap_or_default());
        // what went well is said once and waits as a chip, so the new application is seen whole; what needs the
        // person's review opens by itself
        let review=summary.contains("Review needed.");
        self.sug_open=review.then(||target.to_owned());
        self.sug_moved=None;
        self.message=None;
        if !review {self.say(summary);}
        if self.space!=target {self.say(format!("Ready in {title}. Open it to see next steps."));}
    }
}

// Positioned reads leave the still-running command's output offset intact.
pub(super) fn ask_id(file:&File)->Option<i64>{
    use std::os::unix::fs::FileExt;
    let mut buf=[0;1024];
    let n=file.read_at(&mut buf,0).ok()?;
    std::str::from_utf8(&buf[..n]).ok()?.lines()
        .find_map(|s|s.strip_prefix("kitsune-request ")?.parse().ok())
}
