{
    let invoice=tracker.kind==deadlines::Kind::Invoice;
    label(out,28.,24.,if invoice{"Invoice alerts"}else{"Project deadlines"},23.,ink,650.);
    button(out,704.,22.,96.,"Back",Action::RuleBack,false);
    if let Some(page)=b.alert_page{
        label(out,28.,72.,&tracker.summary,16.,accent,756.);
        if tracker.lines.is_empty(){label(out,28.,152.,"No open items due in this window.",17.,muted,740.);}
        for (i,line) in tracker.lines.iter().skip(page*7).take(7).enumerate(){
            let y=118.+46.*i as f64;
            card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.09));
            label(out,28.,y+13.,line,15.,ink,760.);
        }
        if page>0{button(out,28.,483.,108.,"Previous",Action::Alerts(page-1),false);}
        if (page+1)*7<tracker.lines.len(){button(out,150.,483.,94.,"Next",Action::Alerts(page+1),false);}
        if !tracker.pending.is_empty(){button(out,560.,483.,240.,"Review invoice changes",Action::SalesReview,true);}
    }else if let Some(draft)=&b.draft{
        label(out,28.,72.,&base(&watch.path),15.,accent,760.);
        label(out,28.,133.,"How far ahead should Kitsune look?",18.,ink,755.);
        for (i,(days,caption)) in [(0,"Today"),(7,"7 days"),(30,"30 days")].into_iter().enumerate(){
            button(out,30.+i as f64*138.,181.,128.,caption,Action::Window(days),tracker.kind.days(&draft.text)==Some(days));
        }
        label(out,28.,267.,"Includes overdue items. The list refreshes when the file or local date changes.",15.,ink,765.);
        label(out,28.,303.,if invoice{"New invoices and payment changes need your review before saving."}
          else{"Completed and cancelled projects stay out of the list."},15.,muted,765.);
        label(out,28.,339.,"Local alerts only. Nothing is sent or paid. Quitting pauses this rule.",15.,muted,765.);
        label(out,28.,490.,&draft.message,14.,accent,500.);
        if draft.owner.is_some(){button(out,568.,483.,232.,"Turn on alerts",Action::RuleOn,true);}
    }
}
