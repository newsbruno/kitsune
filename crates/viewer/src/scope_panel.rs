{
    if sample && s.panel==Panel::Hours{
        button(out,28.,419.,166.,"Exit practice",Action::Sample,false);
        if !s.pending.is_empty(){button(out,210.,419.,192.,"Resume review",Action::Review(0),true);}
    }else{button(out,28.,419.,94.,"Back",Action::Back,false);}
    let nav=|count:usize| (s.page>0,(s.page+1)*4<count);
    let mut pages=(false,false);
    if s.panel==Panel::Receipts{
        label(out,28.,73.,"Test receipts",22.,ink,662.);
        label(out,28.,114.,"Each file lists the approval number, event, record IDs, types and versions.",14.,muted,664.);
        for (i,row) in s.receipts.iter().skip(s.page*4).take(4).enumerate(){
            let y=157.+i as f64*48.;
            let delivered=row["status"]=="delivered";
            label(out,28.,y,&format!("Approval #{}    ·    Event {}",row["proposal"],row["event"]),15.,ink,280.);
            label(out,321.,y,if delivered{"Delivered"}else{"Check delivery"},14.,if delivered{good}else{ink},160.);
            button(out,527.,y-8.,165.,if delivered{"Verify again"}else{"Check and retry"},Action::Deliver(row["proposal"].as_i64().unwrap()),!delivered);
        }
        if s.receipts.iter().any(|r|r["status"]=="delivered"){
            button(out,136.,419.,180.,"Open test folder",Action::RevealReceipts,false);
        }
        pages=nav(s.receipts.len());
    }else if let Panel::LogTime(id)=&s.panel{
        if let Some(row)=s.report["watches"]["scope"]["rows"].as_array().and_then(|rows|rows.iter().find(|r|r["id"]==*id)){
            label(out,28.,74.,"Log project time",22.,ink,660.);
            label(out,28.,119.,&format!("{}  /  {}",row["fields"]["title"].as_str().unwrap_or(""),row["fields"]["client"].as_str().unwrap_or("")),16.,ink,660.);
            label(out,28.,168.,"How many whole hours did you work?",14.,muted,660.);
            let r=rect(28.,201.,664.,48.);
            out.push(shape(RoundedRect::from_rect(r,8.*d).to_path(0.1),Some(Paint::Solid(bg)),Some((Paint::Solid(good),d))));
            let mut value=s.person.clone();
            let end=value.char_indices().nth(s.caret).map_or(value.len(),|(b,_)|b);
            value.insert(end,'|');
            label(out,42.,215.,&value,16.,ink,630.);
            label(out,28.,278.,&format!("{} h logged so far   ·   {} h agreed",row["total"].as_f64().unwrap_or(0.),row["fields"]["hours"]),14.,muted,660.);
            button(out,496.,419.,196.,"Preview hours",Action::PreviewTime,true);
        }
    }else{
        label(out,28.,74.,"Project hours",22.,ink,660.);
        let watch=&s.report["watches"]["scope"];
        if watch.is_null(){
            label(out,28.,132.,"See when work goes beyond the hours you agreed with a client.",17.,ink,660.);
            label(out,28.,190.,"Kitsune compares approved time entries with each open project’s budget.",14.,muted,660.);
            label(out,28.,222.,"Preview the impact before you save. No invoice or message is sent.",14.,muted,660.);
            if s.owner{button(out,458.,419.,234.,"Enable hours tracking",Action::EnableHours,true);}
            else{label(out,28.,280.,"Ask an owner to enable tracking.",14.,muted,660.);}
        }else if let Some(rows)=watch["rows"].as_array(){
            label(out,28.,112.,"Open projects   /   Logged hours compared with the agreement",14.,muted,660.);
            if rows.is_empty(){label(out,28.,176.,"Add an open project to start tracking hours.",15.,ink,650.);}
            for (i,row) in rows.iter().skip(s.page*4).take(4).enumerate(){
                let y=154.+i as f64*53.;
                let f=&row["fields"];
                let left=row["remaining"].as_f64().unwrap_or(0.);
                label(out,28.,y,f["title"].as_str().unwrap_or("Project"),16.,ink,223.);
                label(out,28.,y+21.,f["client"].as_str().unwrap_or(""),13.,muted,223.);
                label(out,263.,y,&format!("{} / {} h",row["total"].as_f64().unwrap_or(0.),f["hours"]),15.,ink,226.);
                let detail=if left<0.{format!("{} h over budget",-left)}else if left==0.{"At budget".into()}else{format!("{left} h remaining")};
                label(out,263.,y+21.,&detail,13.,if left<0.{ink}else{good},240.);
                if s.owner && (!sample || s.pending.is_empty()){button(out,528.,y,164.,"Log time",Action::LogTime(row["id"].as_str().unwrap().into()),false);}
            }
            pages=nav(rows.len());
        }else{label(out,28.,152.,"Hours unavailable. Check the reporting limits before adding time.",14.,ink,660.);}
    }
    if pages.0{button(out,452.,419.,114.,"Previous",Action::Page(s.page-1),false);}
    if pages.1{button(out,578.,419.,114.,"Next",Action::Page(s.page+1),false);}
}
