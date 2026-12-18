{
    let owner=draft.owner.as_ref();
    let filter=watched_sales::Filter::parse(&draft.text);
    label(out,28.,24.,"Automate new sales",23.,ink,630.);
    button(out,703.,22.,97.,"Back",Action::RuleBack,false);
    label(out,28.,68.,&format!("{}   /   {}",base(&watch.path),owner.map_or("Company setup",|o|o.1.as_str())),15.,accent,770.);
    if let Some(rule)=&watch.rule{
        label(out,28.,123.,"Rule is on",22.,ink,740.);
        label(out,28.,168.,&rule.filter.description(),17.,ink,745.);
        label(out,28.,206.,&format!("Deals saved during this watch · {}",rule.saved),15.,accent,745.);
        button(out,590.,484.,210.,"Turn off rule",Action::RuleOff,true);
    }else{
        label(out,28.,108.,"Choose an example or edit the sentence. Use whole dollars for a minimum.",15.,muted,770.);
        card(out,rect(28.,141.,772.,54.),9.,alpha(ink,0.055));
        let mut text=draft.text.clone();
        let byte=text.char_indices().nth(draft.caret).map_or(text.len(),|(i,_)|i);
        text.insert(byte,'|');
        label(out,43.,157.,&text,17.,ink,735.);
        button(out,28.,208.,148.,"All new orders",Action::Example("Save new orders"),false);
        button(out,188.,208.,175.,"Open from $1,000",Action::Example("Save new open orders at least $1000"),false);
        button(out,373.,208.,168.,"Won from $2,000",Action::Example("Save new won orders at least $2000"),false);
        if let Some(filter)=filter{
            label(out,28.,267.,&filter.description(),17.,accent,770.);
            if owner.is_some() && watch.sales.ready(){
                button(out,569.,484.,231.,"Approve and turn on",Action::RuleOn,true);
            }
        }else{
            label(out,28.,267.,"Try “Save new open orders at least $500” or choose an example.",16.,ink,765.);
        }
        if owner.is_none() && draft.setup{
            button(out,569.,484.,231.,"Set up company",Action::SetupCompany,true);
        }
    }
    for (i,line) in [
        "Only future order IDs in this file qualify. Other new orders stay available for review.",
        "Kitsune can add contacts and deals. Open deals also get a follow-up task.",
        "Existing records stay unchanged. No emails, invitations or payments are sent.",
        "Runs across workspaces until you stop the rule, stop watching or quit.",
    ].iter().enumerate(){
        label(out,28.,319.+i as f64*31.,line,15.,muted,765.);
    }
    label(out,28.,490.,&draft.message,14.,accent,518.);
}
