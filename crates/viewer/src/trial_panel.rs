{
    let memory=&b.memory;
    let trial=&memory.trial;
    if let Some((_,preview,change))=&memory.label_preview{
        let client=preview["client"].as_str().unwrap_or_default();
        let rule=change.rule;
        let undo=change.undo;
        label(out,28.,24.,rule.title(),23.,ink,720.);
        label(out,28.,80.,if undo{"Undo this checklist change"}else{"Bring this checklist into the app"},18.,ink,762.);
        label(out,28.,124.,&format!("{}   /   {client}",preview["topic"].as_str().unwrap_or_default()),15.,muted,765.);
        let (old,new)=if !change.status{("Live count","Original tip")}else if undo{(rule.after(),rule.before())}else{(rule.before(),rule.after())};
        for (i,(title,text)) in [("Now",old),("After approval",new)].into_iter().enumerate(){
            let y=177.+i as f64*83.;
            card(out,rect(28.,y,772.,67.),10.,alpha(if i==0{ink}else{accent},0.06));
            label(out,47.,y+23.,title,14.,muted,154.);
            label(out,209.,y+22.,client,16.,ink,344.);
            label(out,584.,y+22.,text,16.,accent,196.);
        }
        let scope=if rule.sales(){"Won deals for this client, including those already billed."}
            else{"Unpaid invoices for this client without an active reminder."};
        label(out,28.,349.,scope,15.,ink,766.);
        label(out,28.,382.,match (change.count,undo){
            (true,false)=>"The dashboard tip will show a live count of matching rows.",
            (true,true)=>"The dashboard tip will return to its original text.",
            _=>"Your existing dashboard text stays unchanged."
        },14.,muted,766.);
        label(out,28.,415.,"Everyone using this app sees the change. No records or messages are created.",14.,muted,766.);
        button(out,28.,487.,103.,"Cancel",Action::CancelLabel,false);
        button(out,559.,487.,241.,if undo{"Undo app change"}else{"Approve app change"},Action::ApplyLabel,true);
    }else{
    label(out,28.,24.,"Workflow trial",23.,ink,470.);
    button(out,675.,20.,125.,"Outcomes",Action::TrialBack,false);
    if let Some(state)=trial["state"].as_str(){
        let phase=match state{"active"=>"Running","kept"=>"Checklist kept",_=>"Ready for review"};
        label(out,28.,78.,&format!("{phase}   /   {}   ·   {}",trial["client"].as_str().unwrap(),trial["topic"].as_str().unwrap()),16.,accent,760.);
        label(out,28.,126.,trial["step"].as_str().unwrap(),18.,ink,760.);
        let metric=match trial["topic"].as_str(){Some("Payment reminder")=>"marked paid",Some("Project assignment")=>"closed",_=>"with verification notes"};
        label(out,28.,176.,&format!("{}   ·   {}",if state=="active"{"Ends"}else{"Ended"},trial["end"].as_str().unwrap()),14.,muted,760.);
        for (i,(name,hits,total)) in [("Before approval","prior_hits","before"),("During trial","hits","cases")].iter().enumerate(){
            let y=231.+i as f64*55.;
            card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.09));
            label(out,28.,y+16.,name,16.,ink,238.);
            let count=if trial[*total]==0{"No new cases yet".to_owned()}else{format!("{} of {} {metric}",trial[*hits],trial[*total])};
            label(out,286.,y+16.,&count,16.,ink,493.);
        }
        let hint=match state{
            "active"=>"End early to freeze results and decide whether to keep this step.",
            "kept"=>"New matching decisions still require the check. Measurement has stopped.",
            _ if trial["cases"]==0=>"No new cases were recorded. Remove this trial to try again.",
            _=>"Keep the check for future decisions or remove it and return to the earlier workflow."
        };
        label(out,28.,363.,hint,15.,ink,766.);
        label(out,28.,403.,"The groups may have different follow-up times. Counts alone cannot prove improvement.",14.,muted,765.);
        if state=="active"{
            button(out,570.,487.,230.,"End and review",Action::ChangeTrial("end"),false);
        }else{
            let edit=AppChange::preview(&self.world,trial);
            if let Some(rule)=AppRule::for_trial(trial){
                match edit{
                    Some(change)=>{
                        if change.undo{button(out,28.,487.,182.,"Open app",Action::ShowTrialApp,false);}
                        button(out,556.,487.,244.,if change.undo{"Preview undo"}else if rule.sales(){"Preview sales change"}else{"Preview invoice change"},Action::PreviewLabel,!change.undo);
                    }
                    None if !self.world.spaces.contains_key(rule.space())=>{
                        button(out,556.,487.,244.,&format!("Create {}",rule.title()),Action::CreateTrialApp,false);
                    }
                    None=>label(out,340.,495.,"Custom app layout preserved.",14.,muted,450.),
                }
            }
            if !edit.is_some_and(|p|p.undo){
                button(out,28.,487.,182.,if state=="kept"{"Remove checklist"}else{"Remove trial"},Action::ChangeTrial("remove"),false);
            }
            if state=="review" && trial["cases"]!=0{
                button(out,577.,487.,223.,"Keep checklist",Action::ChangeTrial("keep"),true);
            }
        }
    }else if let Some(pattern)=memory.outcomes.patterns.get(index){
        label(out,28.,78.,&pattern.title,17.,accent,760.);
        label(out,28.,122.,"Add this check before saving matching decisions",16.,ink,766.);
        card(out,rect(28.,159.,772.,55.),10.,alpha(accent,0.065));
        label(out,46.,175.,Store::trial_step(&pattern.topic),16.,ink,732.);
        label(out,28.,242.,"Trial duration",14.,muted,766.);
        for (i,days) in [7,14,30].into_iter().enumerate(){
            button(out,30.+i as f64*131.,275.,120.,&format!("{days} days"),Action::TrialDays(days),days==memory.days);
        }
        label(out,28.,338.,&format!("Baseline   ·   {}",pattern.evidence),15.,ink,762.);
        label(out,28.,376.,"Only new references for this client and action count, up to 100 cases.",14.,muted,766.);
        label(out,28.,401.,"The check stops at the end. No records are changed automatically.",14.,muted,766.);
        button(out,550.,487.,250.,"Approve and start trial",Action::ApproveTrial,true);
    }
    label(out,28.,450.,&b.message,14.,accent,764.);
    }
}
