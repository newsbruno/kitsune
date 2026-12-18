{
    let n=self.attention.count();
    let index=index.min(n.saturating_sub(1));
    label(out,28.,23.,"Needs attention",22.,ink,405.);
    button(out,696.,20.,104.,"Overview",Action::Overview(*page),false);
    if let Some(f)=self.attention.visible().nth(index){
        if index>0{button(out,374.,20.,102.,"Previous",Action::Finding(index-1),false);}
        label(out,491.,27.,&format!("{} / {n}",index+1),14.,muted,90.);
        if index+1<n{button(out,584.,20.,84.,"Next",Action::Finding(index+1),false);}
        label(out,28.,87.,&f.title,22.,ink,766.);
        label(out,28.,128.,&f.sources,14.,accent,765.);
        for (top,caption,body) in [(179.,"Evidence",f.evidence.as_str()),(267.,"Why it matters",f.impact.as_str()),(356.,"Next step",f.next)]{
            label(out,28.,top,caption,13.,muted,766.);
            let lines=self.fonts.wrap(body,15.*d,Face::SANS,754.*d);
            for (i,line) in lines.lines().take(3).enumerate(){
                label(out,28.,top+23.+i as f64*19.,line,15.,ink,766.);
            }
        }
        if let Some(hint)=b.memory.hint(f).filter(|_|b.message.is_empty()){
            label(out,28.,454.,&hint,14.,accent,637.);
            button(out,680.,445.,120.,"History",Action::Memory(0),false);
        }else{
            label(out,28.,454.,if b.message.is_empty(){"Review a local action or prepare a request in chat."}else{&b.message},13.,muted,768.);
        }
        button(out,28.,490.,171.,"Dismiss for now",Action::Dismiss(f.key()),false);
        button(out,396.,490.,171.,"Prepare request",Action::PrepareFinding(f.key()),false);
        let action=match f.action["action"].as_str(){Some("assign")=>"Assign owner",Some("remind")=>"Set reminder",_=>"Create review item"};
        button(out,585.,490.,215.,action,Action::Resolve(f.key()),true);
    }
}
