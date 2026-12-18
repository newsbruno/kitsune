{
    let g=&review.options[0];
    let existing=s.flows.iter().find(|p|p.subject.to_lowercase()==g.key.to_lowercase() && p.requirement.to_lowercase()==g.field.to_lowercase());
    let rows=existing.and_then(|p|s.report["watches"][&p.key]["rows"].as_array());
    let (added,items)=g.compare(rows.into_iter().flatten().filter_map(|r|
        Some((r["fields"]["title"].as_str()?,r["status"]=="covered"))));
    label(out,28.,67.,&g.summary(),18.,ink,493.);
    if review.options.len()>1{button(out,526.,60.,166.,"Next gap  →",Action::NextGap,false);}
    label(out,28.,102.,if existing.is_some(){"Filled cells need review. No approval or saved item will be removed."}else{"Track these IDs only if this field is required. The original file stays unchanged."},13.,muted,660.);
    if s.company.is_none(){
        label(out,28.,145.,"Company name",14.,muted,160.);
        let r=rect(190.,134.,502.,38.);
        out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),None,Some((Paint::Solid(good),d))));
        let mut value=s.person.clone();
        value.insert(value.char_indices().nth(s.caret.min(value.len())).map_or(value.len(),|(b,_)|b),'|');
        label(out,202.,144.,&value,15.,ink,470.);
    }else if existing.is_some(){
        label(out,28.,144.,&format!("{} new  ·  {} already tracked",added,items.len()-added),15.,ink,665.);
    }else{
        label(out,28.,144.,"Create a local workflow. Link evidence as it arrives.",15.,ink,665.);
    }
    label(out,28.,184.,&g.key,13.,muted,328.);
    label(out,380.,184.,&g.field,13.,muted,310.);
    for (i,(id,status)) in items.iter().skip(s.page*5).take(5).enumerate(){
        let yy=211.+i as f64*29.;
        label(out,28.,yy,id,15.,ink,330.);
        label(out,380.,yy,status,14.,muted,310.);
    }
    label(out,28.,355.,&format!("Page {} of {}   ·   {}",s.page+1,items.len().div_ceil(5).max(1),review.path.file_name().unwrap_or_default().to_string_lossy()),12.,muted,660.);
    button(out,28.,419.,96.,"Cancel",Action::Close,false);
    if s.page>0{button(out,136.,419.,100.,"Previous",Action::Page(s.page-1),false);}
    if (s.page+1)*5<items.len(){button(out,246.,419.,85.,"Next",Action::Page(s.page+1),false);}
    button(out,457.,419.,235.,if existing.is_none(){"Create workflow"}else if added==0{"Open workflow"}else{"Add new IDs"},Action::TrackGaps,true);
}
