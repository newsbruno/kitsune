{
    let rows=&b.memory.rows;
    let pages=rows.len().div_ceil(5).max(1);
    let page=page.min(pages-1);
    label(out,28.,25.,"Decision history",22.,ink,555.);
    if !rows.is_empty() && b.memory.confirm.is_none(){
        button(out,550.,22.,130.,"Outcomes",Action::Outcomes(0),false);
    }
    button(out,700.,22.,100.,"Back",Action::MemoryBack,false);
    label(out,28.,72.,"Last 100 guided decisions in this company. Status reflects the current local record.",14.,muted,766.);
    for (i,row) in rows.iter().skip(page*5).take(5).enumerate(){
        let y=116.+64.*i as f64;
        card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.09));
        label(out,28.,y+12.,row["client"].as_str().unwrap_or(""),16.,ink,204.);
        label(out,28.,y+35.,row["date"].as_str().unwrap_or(""),13.,muted,204.);
        label(out,247.,y+12.,row["topic"].as_str().unwrap_or(""),15.,ink,295.);
        label(out,247.,y+35.,row["reference"].as_str().unwrap_or(""),13.,muted,295.);
        if let Some(date)=row["observed"].as_str(){
            let label_text=match row["result"].as_str(){Some("paid")=>"Marked paid",Some("closed")=>"Project closed",_=>"Note recorded"};
            label(out,552.,y+12.,label_text,14.,accent,245.);
            label(out,552.,y+35.,date,13.,muted,245.);
        }else{label(out,552.,y+22.,row["status"].as_str().unwrap_or(""),14.,accent,245.);}
    }
    if rows.is_empty(){label(out,28.,165.,"No saved decisions yet.",17.,muted,740.);}
    if b.memory.confirm.is_some(){
        label(out,28.,447.,"Clear this history for all owners? Company records and the audit log will stay.",14.,ink,760.);
        button(out,28.,488.,110.,"Cancel",Action::ClearMemory(false),false);
        button(out,614.,488.,186.,"Clear history",Action::ClearMemory(true),true);
    }else{
        if !rows.is_empty(){button(out,28.,488.,144.,"Clear history…",Action::ClearMemory(false),false);}
        if page>0{button(out,527.,488.,101.,"Previous",Action::Memory(page-1),false);}
        if pages>1{label(out,643.,495.,&format!("{} / {pages}",page+1),13.,muted,71.);}
        if page+1<pages{button(out,720.,488.,80.,"Next",Action::Memory(page+1),false);}
        label(out,28.,447.,&b.message,13.,muted,756.);
    }
}
