{
    let pages=r.clients.len().div_ceil(5).max(1);
    let page=(*page).min(pages-1);
    label(out,28.,22.,"Company overview",22.,ink,450.);
    if !b.memory.rows.is_empty(){button(out,524.,20.,165.,"Decision history",Action::Memory(0),false);}
    button(out,705.,20.,95.,"Back",Action::RuleBack,false);
    for (i,w) in self.watches.iter().enumerate(){
        let checking=if w.baseline.is_none(){"Checking · "}else{""};
        button(out,28.+i as f64*260.,70.,249.,&format!("{checking}{}",base(&w.path)),Action::SelectSource(w.space.clone()),i==0);
    }
    let totals=[("Won sales",r.won.map(overview::money)),("Unpaid invoices",r.unpaid.map(overview::money)),
        ("Open projects",r.projects.map(|n|n.to_string()))];
    for (i,(name,amount)) in totals.iter().enumerate(){
        let a=28.+i as f64*260.;
        label(out,a,131.,name,14.,muted,235.);
        label(out,a,155.,amount.as_deref().unwrap_or("—"),24.,ink,250.);
    }
    let summary=if r.duplicate{"Multiple files of one type. Stop one to show that total.".into()}
        else if r.won.is_some() && r.unpaid.is_some(){format!("{} invoices match won orders   ·   {} to check",r.linked,r.checks)}
        else{"Watch sales, invoices and projects to compare them here.".into()};
    let attention=self.attention.count();
    label(out,28.,202.,&summary,14.,accent,if attention>0{554.}else{764.});
    if attention>0{
        button(out,606.,194.,194.,&format!("Needs attention · {attention}"),Action::Finding(0),true);
    }
    for (left,title) in [(28.,"Client"),(216.,"Won"),(350.,"Unpaid"),(480.,"Projects"),(576.,"Details")]{
        label(out,left,246.,title,13.,muted,160.);
    }
    for (i,c) in r.clients.iter().skip(page*5).take(5).enumerate(){
        let y=274.+40.*i as f64;
        card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.10));
        let note=if let Some(issue)=&c.issue{issue.clone()}else if c.unassigned>0{format!("{} unassigned",c.unassigned)}
            else if c.linked>0{format!("{} matched",c.linked)}else{String::new()};
        for (left,text,width) in [(28.,c.name.clone(),178.),(216.,if c.orders>0{overview::money(c.won)}else{"—".into()},124.),
            (350.,if c.invoices>0{overview::money(c.unpaid)}else{"—".into()},120.),
            (480.,if c.projects>0{c.projects.to_string()}else{"—".into()},80.),(576.,note,223.)]{
            label(out,left,y+11.,&text,14.,if left==576. && (c.issue.is_some()||c.unassigned>0){accent}else{ink},width);
        }
    }
    label(out,28.,493.,if b.message.is_empty(){"Grouped by client name. Select a file above to manage it."}else{&b.message},13.,muted,493.);
    if page>0{button(out,538.,485.,98.,"Previous",Action::Overview(page-1),false);}
    label(out,644.,493.,&format!("{} / {pages}",page+1),13.,muted,70.);
    if page+1<pages{button(out,714.,485.,86.,"Next",Action::Overview(page+1),false);}
}
