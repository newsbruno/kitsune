{
    use agent_files::Command as T;
    let act=Action::Tree;
    label(out,28.,20.,if tree.sample{"Agent files   /   Sample"}else{"Agent files   /   Company"},21.,ink,392.);
    button(out,424.,19.,162.,if tree.sample{"My company"}else{"Explore sample"},act(T::Open(!tree.sample)),false);
    button(out,594.,19.,100.,"Refresh",act(T::Open(tree.sample)),false);
    button(out,702.,19.,98.,"Files",act(T::Close),false);
    if let Some(snap)=&tree.snapshot{
        let mut link_hits=Vec::new();
        let stale=!tree.sample && (self.record_cursor!=snap.at || self.rev!=snap.world_revision);
        let detail=if stale{"Changes available · Refresh before exporting".into()}else{
            format!("{} files   ·   Record revision {}   ·   App revision {}",snap.files.len(),snap.at,snap.world_revision)
        };
        label(out,28.,58.,&detail,13.,if stale{accent}else{muted},753.);
        let pane=rect(28.,94.,240.,355.);
        card(out,pane,10.,alpha(ink,0.045));
        let prefix=if tree.dir.is_empty(){String::new()}else{format!("{}/",tree.dir)};
        if tree.dir.is_empty(){
            label(out,42.,111.,"Company root",14.,ink,201.);
        }else{
            button(out,35.,102.,220.,&format!("↑  /{}",tree.dir),act(T::Up),false);
        }
        for (n,item) in tree.entries.iter().skip(tree.page*8).take(8).enumerate(){
            let path=format!("{prefix}{item}");
            let chosen=path==tree.path;
            let text=if item.ends_with('/'){format!("›   {item}")}else{item.clone()};
            button(out,35.,139.+n as f64*33.,221.,&text,act(T::Select(path)),chosen);
        }
        if tree.page>0{button(out,35.,411.,94.,"Previous",act(T::Previous),false);}
        if (tree.page+1)*8<tree.entries.len(){button(out,162.,411.,94.,"Next",act(T::Next),false);}
        let heading=if tree.path.is_empty(){"Choose a file or folder"}else{&tree.path};
        label(out,289.,102.,heading,16.,ink,388.);
        if !tree.path.is_empty(){button(out,683.,95.,117.,"Copy path",act(T::Copy),false);}
        if tree.blocks.is_empty(){
            label(out,290.,162.,"Records contain the data. Links connect related records.",14.,ink,490.);
            label(out,290.,196.,"Open a JSON file on the left to inspect it.",14.,muted,490.);
            label(out,290.,230.,"AGENTS.md explains how to propose an edit.",14.,muted,490.);
        }else{
            for (i,line) in tree.blocks.iter().skip(tree.block*13).take(13).enumerate(){
                if tree.path.starts_with("links/"){
                    if let Some(target)=line.trim().strip_prefix("\"path\": \"").and_then(|v|v.trim_end_matches(',').strip_suffix('"'))
                        .filter(|p|p.starts_with("records/") && snap.files.contains_key(*p)){
                        let top=144.+i as f64*19.;
                        let r=rect(290.,top-1.,490.,18.);
                        card(out,r,4.,alpha(accent,if r.contains(self.mouse){0.18}else{0.075}));
                        label(out,300.,top,&format!("Open  →  {target}"),13.,ink,469.);
                        link_hits.push((r,Press::Book(act(T::Select(target.to_owned())))));
                        continue
                    }
                }
                self.mono(out,&self.fitted(line,13.*d,490.*d),Point::new(x+291.*d,y+(144.+i as f64*19.)*d),12.5*d,if line.contains("\"version\""){accent}else{ink});
            }
        }
        if let Some(p)=&tree.related{
            button(out,287.,411.,154.,if p.starts_with("links/"){"View links  →"}else if p.starts_with("watches/"){"View evidence  →"}else{"Open record  →"},act(T::Select(p.clone())),false);
        }
        if tree.blocks.len()>13{
            label(out,467.,419.,&format!("{} / {}",tree.block+1,tree.blocks.len().div_ceil(13)),12.,muted,110.);
            if tree.block>0{button(out,575.,411.,97.,"Page up",act(T::SelectPrev),false);}
            if (tree.block+1)*13<tree.blocks.len(){button(out,680.,411.,120.,"Page down",act(T::SelectNext),false);}
        }
        if tree.confirm{
            label(out,28.,474.,"Create a private copy of all files in this snapshot?",14.,ink,475.);
            label(out,28.,501.,"It may contain business data. Keep it out of Git.",13.,muted,490.);
            button(out,533.,484.,92.,"Cancel",act(T::Cancel),false);
            button(out,635.,484.,165.,"Create checkout",act(T::Confirm),true);
        }else{
            label(out,28.,473.,&tree.message,13.,muted,540.);
            label(out,28.,499.,"Private file links are excluded. Records can contain sensitive data.",12.,muted,540.);
            if !stale {button(out,592.,478.,208.,"Export private checkout",act(T::Export),true);}
        }
        hits.extend(link_hits);
    }else{
        label(out,28.,145.,&tree.message,15.,ink,744.);
    }
}
