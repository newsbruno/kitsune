{
    label(out,28.,25.,"Automations",23.,ink,400.);
    button(out,704.,21.,96.,"Back",Action::RuleBack,false);
    if let Some(rule)=center.rules.get(center.index){
        let path=Path::new(rule["path"].as_str().unwrap_or(""));
        let active=self.watches.iter().any(|w|w.matches(rule) && w.active());
        let state=if active{"Active"}else{"Paused"};
        if center.rules.len()>1{
            if center.index>0{button(out,395.,21.,97.,"Previous",Action::Center(center.index-1),false);}
            label(out,505.,28.,&format!("{} / {}",center.index+1,center.rules.len()),13.,muted,76.);
            if center.index+1<center.rules.len(){button(out,585.,21.,87.,"Next",Action::Center(center.index+1),false);}
        }
        label(out,28.,84.,&format!("{state}   ·   {}   /   {}",rule["space"].as_str().unwrap(),base(path)),15.,if active{accent}else{muted},750.);
        label(out,28.,119.,rule["sentence"].as_str().unwrap(),21.,ink,760.);
        label(out,28.,157.,if rule["sentence"].as_str().is_some_and(|s|s.contains(" alerts · ")){
            "Local alerts only. No automatic record changes or messages."
        }else{"Can add contacts, deals and follow-up tasks. No edits or messages."},14.,muted,760.);
        label(out,28.,216.,"Recent activity",16.,ink,450.);
        let events=rule["events"].as_array().unwrap();
        if center.page>0{button(out,581.,208.,100.,"Newer",Action::History(-1),false);}
        if (center.page+1)*4<events.len(){button(out,695.,208.,105.,"Older",Action::History(1),false);}
        for (i,event) in events.iter().skip(center.page*4).take(4).enumerate(){
            let yy=254.+i as f64*43.;
            card(out,rect(28.,yy,772.,1.),0.,alpha(ink,0.09));
            label(out,28.,yy+13.,event[0].as_str().unwrap(),13.,muted,169.);
            label(out,201.,yy+12.,event[1].as_str().unwrap(),14.,ink,595.);
        }
        if active{
            button(out,607.,485.,193.,"Pause rule",Action::RuleOff,true);
        }else if center.confirm{
            label(out,28.,444.,"Remove this rule and its history? CRM records and files will stay.",14.,ink,765.);
            button(out,28.,485.,115.,"Cancel",Action::Forget(false),false);
            button(out,607.,485.,193.,"Remove rule",Action::Forget(true),true);
        }else{
            button(out,28.,485.,135.,"Remove…",Action::Forget(false),false);
            button(out,588.,485.,212.,"Review and resume",Action::Resume,true);
        }
    }else{
        label(out,28.,143.,"No saved rules",21.,ink,730.);
        label(out,28.,189.,"Open a sales, invoice or project table and choose Files → Watch.",15.,muted,760.);
        label(out,28.,221.,"Your rules will appear here after you approve them.",15.,muted,760.);
    }
    if !center.confirm{label(out,28.,444.,&b.message,14.,accent,766.);}
}
