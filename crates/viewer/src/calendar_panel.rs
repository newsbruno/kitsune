{
    let title=s.event["title"].as_str().unwrap_or("");
    let deal=s.event["deal"].as_str().unwrap_or("");
    let index=s.event["index"].as_u64().unwrap_or(0) as usize;
    let count=s.event["count"].as_u64().unwrap_or(1) as usize;
    label(out,28.,71.,if s.exported{"Calendar file ready"}else{"Plan a follow-up"},22.,ink,662.);
    label(out,28.,112.,&format!("All-day event   /   Task {} of {}",index+1,count),13.,muted,460.);
    if index>0{button(out,463.,99.,109.,"Previous",Action::Schedule(deal.into(),index-1),false);}
    if index+1<count{button(out,582.,99.,110.,"Next task",Action::Schedule(deal.into(),index+1),false);}
    let wrapped=self.fonts.wrap_as(title,16.*d,Face::SANS,650.*d,true);
    for (i,line) in wrapped.lines().take(3).enumerate(){
        label(out,28.,143.+i as f64*21.,line,16.,ink,660.);
    }
    label(out,28.,218.,"Date   /   YYYY-MM-DD",14.,muted,655.);
    let box_=rect(28.,245.,255.,44.);
    out.push(shape(RoundedRect::from_rect(box_,8.*d).to_path(0.1),Some(Paint::Solid(bg)),Some((Paint::Solid(if s.exported{line}else{good}),d))));
    let mut value=s.person.clone();
    if !s.exported{
        let end=value.char_indices().nth(s.caret).map_or(value.len(),|(b,_)|b);
        value.insert(end,'|');
        button(out,303.,250.,150.,"Tomorrow",Action::Date(false),false);
        button(out,465.,250.,168.,"In one week",Action::Date(true),false);
    }
    label(out,43.,258.,&value,16.,ink,225.);
    label(out,28.,311.,"The file includes the task title and date. No invitations or reminders are sent.",14.,muted,665.);
    label(out,28.,339.,if sample{"Practice uses fictional data. Importing will add an event to your calendar."}
        else{"This is a one-time export. Later edits in Kitsune won’t update the calendar."},13.,muted,664.);
    button(out,28.,419.,97.,"Back",Action::Back,false);
    if s.exported{
        button(out,314.,419.,171.,"Show in Finder",Action::ShowCalendar,false);
        button(out,495.,419.,197.,"Open in Calendar",Action::OpenCalendar,true);
    }else{
        button(out,483.,419.,209.,"Save calendar file",Action::SaveCalendar,true);
    }
}
