{
    use intelligence::Command as I;
    let action=Action::Insight;
    let title=if review.data.as_ref().is_some_and(|r|r.sample){"Company insights   /   Sample"}else{"Company insights"};
    label(out,28.,20.,title,22.,ink,410.);
    button(out,718.,18.,82.,"Files",action(I::Back),false);
    if let Some(r)=&review.data{
        let source_count=r.sources.iter().filter(|s|s.usable).count();
        let partial=r.omitted>0 || r.omitted_findings>0 || r.sources.iter().any(|s|s.partial || !s.usable);
        let status=if partial{"Partial coverage"}else{"Local review"};
        label(out,28.,55.,&format!("{status}   ·   {source_count} files read   ·   {}",r.date),13.,if partial{accent}else{muted},750.);
        button(out,465.,18.,121.,"Overview",action(I::Overview),!review.sources && review.detail.is_none());
        button(out,594.,18.,115.,"Sources",action(I::Sources),review.sources);
        let mut pages=0;
        if let Some(f)=review.detail.and_then(|n|r.findings.get(n)){
            label(out,28.,105.,&f.title,20.,ink,770.);
            card(out,rect(28.,149.,772.,153.),10.,alpha(ink,0.045));
            label(out,44.,165.,"Supporting records",14.,accent,680.);
            let proof=f.proof.split(" / ").map(|v|self.fonts.wrap(v,14.*d,Face::SANS,720.*d)).collect::<Vec<_>>().join("\n");
            for (i,line) in proof.lines().take(5).enumerate(){
                label(out,44.,191.+20.*i as f64,line,14.,ink,734.);
            }
            label(out,28.,324.,"Suggested next step",13.,muted,700.);
            label(out,28.,348.,&f.action,16.,ink,768.);
            if !r.sample{
                button(out,28.,398.,206.,"Prepare an AI request",action(I::Prepare),true);
                label(out,249.,405.,&format!("{} files will be attached. Review before sending.",f.sources.len()),13.,muted,550.);
            }else{
                label(out,28.,402.,"This is fictional data. Open Files to review your own records.",14.,muted,744.);
            }
        }else if review.sources{
            let coverage=if r.omitted>0{format!("{} more files outside this review. Only the eight most recent links are scanned.",r.omitted)}
                else{"Source coverage   ·   Amounts stay separate for each file".into()};
            label(out,28.,96.,&coverage,15.,ink,755.);
            pages=r.sources.len().div_ceil(5);
            for (i,s) in r.sources.iter().enumerate().skip(review.page*5).take(5){
                let y=133.+(i%5) as f64*65.;
                card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.1));
                label(out,28.,y+8.,&format!("{}   /   {}",s.name,s.role),14.,ink,370.);
                label(out,410.,y+8.,&s.coverage,12.5,if s.partial||!s.usable{accent}else{muted},385.);
                let metrics=r.metrics.iter().filter(|m|m.source==i).map(|m|format!("{} {} · {}",m.label,m.value,m.proof)).collect::<Vec<_>>();
                let note=if metrics.is_empty(){
                    match s.role.as_str(){
                        "Document"=>"Checked for customer names tied to ownership issues.",
                        "Customers"=>"Matched by customer name, ignoring case and repeated spaces.",
                        "Unclassified"=>"No recognized record type. Check column names.",
                        "Projects"=>"Checked open work for missing owners and elapsed deadlines.",
                        _=>"No amounts summarized.",
                    }.to_string()
                }else{metrics.join("     /     ")};
                label(out,28.,y+32.,&note,12.5,muted,768.);
            }
        }else{
            let mut metrics=r.metrics.iter().collect::<Vec<_>>();
            metrics.sort_by_key(|m|match m.label.as_str(){"Won sales"=>0,"Open pipeline"=>1,_=>2});
            if metrics.is_empty(){
                card(out,rect(28.,88.,772.,88.),10.,alpha(ink,0.04));
                label(out,44.,104.,"No sales or invoice amounts to summarize",16.,ink,720.);
                label(out,44.,135.,"Open Sources to check the recognized file types and coverage.",14.,muted,720.);
            }
            for (i,m) in metrics.iter().take(3).enumerate(){
                let x=28.+i as f64*261.;
                card(out,rect(x,88.,249.,96.),10.,alpha(ink,0.046));
                label(out,x+14.,99.,&m.label,13.,muted,217.);
                label(out,x+14.,119.,&m.value,23.,ink,217.);
                let src=&r.sources[m.source];
                label(out,x+14.,158.,&format!("{} · {}",src.name,if src.partial{"sample only"}else{m.proof.split(" · ").next().unwrap_or("")}),12.,if src.partial{accent}else{muted},219.);
            }
            pages=r.findings.len().div_ceil(3);
            label(out,28.,200.,&format!("Review items   ·   {}{}",r.findings.len(),if r.omitted_findings>0{" shown · additional items omitted"}else{""}),15.,ink,545.);
            if metrics.len()>3{label(out,552.,201.,"More figures in Sources",13.,muted,248.);}
            if r.findings.is_empty(){
                label(out,28.,259.,"No issues flagged by the available checks.",16.,ink,760.);
                label(out,28.,291.,"Try linking a customer list with Client and Owner, plus a sales file with Client, Stage and Revenue.",14.,muted,770.);
            }
            for (i,f) in r.findings.iter().enumerate().skip(review.page*3).take(3){
                let y=230.+(i%3) as f64*75.;
                card(out,rect(28.,y,772.,1.),0.,alpha(ink,0.10));
                card(out,rect(28.,y+18.,7.,7.),4.,if f.priority<2{accent}else{muted});
                label(out,48.,y+10.,&f.title,15.,ink,590.);
                label(out,48.,y+36.,&f.action,13.,muted,599.);
                button(out,654.,y+17.,146.,"View evidence",action(I::Details(i)),false);
            }
        }
        if !r.findings.is_empty(){button(out,28.,482.,170.,"Save action list",action(I::Save),true);}
        if !r.sample{button(out,207.,482.,94.,"Refresh",action(I::Start(false)),false);}
        if pages>1{
            if review.page>0{button(out,493.,482.,91.,"Previous",action(I::Page(-1)),false);}
            label(out,600.,490.,&format!("{} / {pages}",review.page+1),13.,muted,88.);
            if review.page+1<pages{button(out,698.,482.,102.,"Next",action(I::Page(1)),false);}
        }
        label(out,28.,522.,if review.note.is_empty(){"Nothing is sent or changed automatically."}else{&review.note},12.,if review.note.is_empty(){muted}else{accent},770.);
    }else{
        label(out,28.,134.,if review.note.is_empty(){"Checking linked files locally…"}else{&review.note},16.,ink,745.);
    }
}
