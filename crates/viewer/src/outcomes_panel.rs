{
    let summary=&b.memory.outcomes;
    let patterns=&summary.patterns;
    let index=index.min(patterns.len().saturating_sub(1));
    label(out,28.,24.,"Outcomes",23.,ink,540.);
    if !b.memory.trial.is_null(){button(out,463.,20.,168.,match b.memory.trial["state"].as_str(){
        Some("active")=>"Running trial",Some("kept")=>"Checklist",_=>"Review trial"},Action::TrialPage(index),true);}
    button(out,649.,20.,151.,"Decision history",Action::OutcomesBack,false);
    label(out,28.,71.,"Later updates to linked records. The counts show what followed each decision.",14.,muted,760.);
    for (i,(action,result)) in [("Payment reminders","marked paid"),("Project assignments","closed"),("Review items","with a note")].iter().enumerate(){
        let m=&summary.metrics[i];
        let y=113.+i as f64*53.;
        card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.09));
        label(out,28.,y+17.,action,15.,ink,210.);
        if m.cases>0{
            label(out,259.,y+17.,&format!("{} of {} {result}",m.observed,m.cases),15.,ink,257.);
            label(out,526.,y+18.,&m.timing(),14.,muted,270.);
        }else{
            label(out,259.,y+18.,"No cases yet",14.,muted,290.);
        }
    }
    if let Some(pattern)=patterns.get(index){
        card(out,rect(28.,287.,772.,161.),12.,alpha(accent,0.055));
        label(out,46.,305.,&pattern.title,17.,ink,710.);
        label(out,46.,339.,&pattern.evidence,14.,muted,710.);
        label(out,46.,377.,"Suggested trial",13.,accent,660.);
        label(out,46.,403.,pattern.suggestion,15.,ink,727.);
        if index>0{button(out,28.,487.,104.,"Previous",Action::Outcomes(index-1),false);}
        if index+1<patterns.len(){button(out,146.,487.,92.,"Next",Action::Outcomes(index+1),false);}
        button(out,370.,487.,212.,"Prepare trial in chat",Action::Trial(index),false);
        if b.memory.trial.is_null(){button(out,597.,487.,203.,"Try a checklist",Action::TrialPage(index),true);}
    }else{
        label(out,28.,318.,"No repeated decisions yet",19.,ink,760.);
        label(out,28.,359.,"Suggestions appear after two distinct cases of the same type for a client.",15.,muted,765.);
    }
    label(out,28.,458.,if b.message.is_empty(){"Timing alone cannot tell you whether the action caused the result."}else{&b.message},13.,muted,765.);
}
