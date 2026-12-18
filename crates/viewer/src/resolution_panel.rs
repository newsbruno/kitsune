{
    let item=&dialog.item;
    let action=item.action["action"].as_str().unwrap_or("");
    let heading=match action{"remind"=>"Save a payment reminder","assign"=>"Assign this project",_=>"Create a review item"};
    label(out,28.,26.,if dialog.saved{"Saved and verified"}else{heading},22.,ink,720.);
    label(out,28.,77.,&item.title,17.,accent,762.);
    label(out,28.,108.,&item.sources,14.,muted,762.);
    if let Some(plan)=&dialog.plan{
        let company=plan["company"].as_str().unwrap_or("");
        label(out,28.,159.,&format!("Company   /   {company}"),15.,muted,765.);
        for (i,row) in plan["summary"].as_array().unwrap().iter().enumerate(){
            label(out,28.,198.+i as f64*34.,row.as_str().unwrap_or(""),16.,ink,765.);
        }
        let detail=if dialog.saved{
            match action{
                "remind"=>"The reminder is active in Company. The invoice remains unpaid.",
                "assign"=>"The local project now has an active owner. The source file still needs updating.",
                _=>"Saved in Company. Add a verification note after checking the evidence."
            }
        }else{"Only the local company changes. Nothing is sent and the source files stay unchanged."};
        label(out,28.,380.,detail,14.,muted,765.);
        if !dialog.saved && plan["check"].is_object(){
            let mark=if plan["checked"]==true{"✓"}else{"○"};
            button(out,28.,337.,772.,&format!("{mark}   {}",plan["check"]["step"].as_str().unwrap()),Action::Acknowledge,plan["checked"]==true);
        }
        if dialog.saved{
            button(out,650.,486.,150.,"Done",Action::ResolutionBack,true);
        }else{
            button(out,28.,486.,110.,"Cancel",Action::ResolutionBack,false);
            if !dialog.fields.is_empty(){button(out,151.,486.,100.,"Edit",Action::ResolutionEdit,false);}
            if plan["check"].is_null() || plan["checked"]==true{
                button(out,571.,486.,229.,"Confirm and save",Action::ResolutionSave,true);
            }else{label(out,406.,492.,"Complete the check above to save.",14.,muted,390.);}
        }
    }else{
        for (i,(_,caption,value)) in dialog.fields.iter().enumerate(){
            let yy=145.+i as f64*85.;
            label(out,28.,yy,caption,14.,muted,755.);
            let r=rect(28.,yy+23.,772.,42.);
            card(out,r,8.,alpha(if dialog.focus==i{accent}else{ink},0.075));
            let mut text=value.clone();
            if dialog.focus==i{
                let at=text.char_indices().nth(dialog.caret).map_or(text.len(),|(i,_)|i);
                text.insert(at,'|');
            }
            label(out,43.,yy+34.,&text,16.,ink,736.);
            hits_input.push((r,Press::Book(Action::ResolutionFocus(i))));
        }
        button(out,28.,486.,110.,"Cancel",Action::ResolutionBack,false);
        button(out,571.,486.,229.,"Review changes",Action::ResolutionPreview,true);
    }
    label(out,28.,432.,&b.message,14.,accent,760.);
}
