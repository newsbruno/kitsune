{
    let sale=f.tab=="sales";
    let review=f.tab=="checks";
    let heading=match f.step.as_str(){
        "create_invoice"=>"Invoice completed work",
        "match_invoice"=>"Review invoice amount",
        "follow_up"=>"Save a payment reminder",
        "assign_owner"=>"Assign an existing project",
        "win" if review=>"Create a project for a won deal",
        "win"=>"Win deal and assign a project",
        "deliver"=>"Confirm delivery and create an invoice",
        "pay"=>"Record a full payment",
        "map"=>if sale{"Import sales"}else{"Import invoices"},
        "connect"=>"Connect your company",
        "sales"=>"Review sales import",
        "invoices"=>"Review invoice import",
        _=>"Live work"
    };
    label(out,28.,22.,heading,21.,ink,450.);
    if sample{button(out,515.,17.,146.,"Reset practice",Action::Live("practice"),false);}
    if let Some(plan)=&f.plan{
        let rows=plan["summary"].as_array().unwrap();
        let count=plan["request"]["ops"].as_array().unwrap().len();
        let org=f.board["company"].as_str().or_else(||f.input["company"].as_str()).unwrap_or("");
        let review=if f.input["watched"]==true{
            format!("{org}   /   {}",f.context)
        }else if review{
            format!("{org}    /    Review before saving")
        }else{format!("{}    /    Review before saving    ·    {} existing rows kept",org,plan["skipped"])};
        label(out,28.,72.,&review,15.,ink,662.);
        let hint=if plan["setup"]==true{"Also sets up shared sales, projects, invoices and their views."}
            else if count==0{"No new records. Open the existing company view."}else{"Nothing is sent. All changes below are saved together."};
        label(out,28.,103.,hint,14.,muted,664.);
        for (i,line) in rows.iter().skip(f.page*5).take(5).enumerate(){
            label(out,28.,147.+i as f64*36.,line.as_str().unwrap_or(""),15.,ink,660.);
        }
        if f.page>0{button(out,28.,326.,110.,"Previous",Action::FlowPage(f.page-1),false);}
        if (f.page+1)*5<rows.len(){button(out,153.,326.,92.,"Next",Action::FlowPage(f.page+1),false);}
        if rows.len()>5{label(out,264.,333.,&format!("Page {} of {}",f.page+1,rows.len().div_ceil(5)),14.,muted,160.);}
        button(out,28.,419.,115.,"Cancel",Action::FlowTab(f.tab),false);
        if !f.fields.is_empty(){button(out,154.,419.,100.,"Edit",Action::FlowEdit,false);}
        button(out,448.,419.,244.,if count==0{"Open company app  →"}else if f.board["owner"]==true{"Confirm and save  →"}else{"Submit for owner review"},Action::FlowSave,true);
    }else if f.step=="map"{
        button(out,28.,419.,110.,"Cancel",Action::FlowTab(f.tab),false);
        if let Some(table)=f.tables.first(){
            label(out,28.,72.,"Click each column to change it. Sample values come from the first row.",15.,ink,665.);
            button(out,28.,109.,664.,&format!("Source   ·   {}    {}",table.name,if f.tables.len()>1{" / Next table →"}else{""}),Action::FlowColumn(4),false);
            for (i,caption) in ["Client",if sale{"Deal title"}else{"Invoice number"},"Amount in USD","Status"].iter().enumerate(){
                let yy=160.+i as f64*50.;
                label(out,28.,yy+8.,caption,14.,muted,155.);
                button(out,190.,yy,502.,&format!("{}   →",table.example(i)),Action::FlowColumn(i),false);
            }
            if !sale{
                button(out,148.,419.,293.,if f.reconcile{"✓ Mark matching invoices paid"}else{"Keep existing status · Change"},Action::FlowMatch,f.reconcile);
            }
            button(out,451.,419.,241.,"Review mapped rows  →",Action::FlowUse,true);
        }else{
            label(out,28.,108.,"Drop a CSV here or open an app with a table first.",19.,ink,664.);
            label(out,28.,162.,if sale{"Example headers    client, deal, usd, status"}else{"Example headers    client, invoice, usd, status"},15.,ink,662.);
            label(out,28.,200.,if sale{"Use New, Contacted, Won or Lost."}else{"Use Unpaid, Reminded or Paid."},14.,muted,662.);
            label(out,28.,238.,"Use up to 100 rows. No data is sent to an AI service for this import.",14.,muted,662.);
        }
    }else if !f.step.is_empty(){
        label(out,28.,75.,&f.context,15.,ink,664.);
        for (i,(_,caption,value)) in f.fields.iter().enumerate(){
            let yy=118.+79.*i as f64;
            label(out,28.,yy,caption,13.,muted,650.);
            let r=rect(28.,yy+22.,664.,39.);
            out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),None,Some((Paint::Solid(if i==f.focus{good}else{line}),d))));
            let mut shown=value.clone();
            if i==f.focus{
                let pos=shown.char_indices().nth(f.caret.min(shown.len())).map_or(shown.len(),|v|v.0);
                shown.insert(pos,'|');
            }
            label(out,41.,yy+31.,&shown,15.,ink,630.);
            presses_input.push((r,Press::Company(Action::FlowFocus(i))));
        }
        button(out,28.,419.,105.,"Cancel",Action::FlowTab(f.tab),false);
        button(out,476.,419.,216.,"Preview changes  →",Action::FlowPreview,true);
    }else{
        let rows=f.board[f.tab].as_array().unwrap();
        let org=f.board["company"].as_str().unwrap_or("Set up your company");
        label(out,145.,26.,org,14.,muted,307.);
        button(out,28.,69.,113.,"Sales",Action::FlowTab("sales"),sale);
        button(out,152.,69.,115.,"Invoices",Action::FlowTab("invoices"),f.tab=="invoices");
        let total=f.board["checks"].as_array().map_or(0,Vec::len);
        if total>0 || review {
            button(out,278.,69.,144.,&format!("Review · {total}"),Action::FlowTab("checks"),review);
        }
        if review {
            label(out,440.,77.,&format!("Delivered, unpaid · ${}",f.board["delivered_open_usd"].as_str().unwrap_or("0.00")),14.,ink,254.);
        }
        if !sample && !review{button(out,451.,69.,241.,if f.board["ready"]!=true{"Connect company app  →"}else if sale{"Open sales app  →"}else{"Open invoice app  →"},Action::FlowApp,false);}
        if review && rows.is_empty(){
            label(out,28.,157.,"No linked work needs review.",17.,ink,662.);
        }else if rows.is_empty(){
            label(out,28.,157.,if sale{"Win a deal, assign the work and invoice after delivery."}else{"View balances and record payments here."},17.,ink,662.);
            label(out,28.,193.,"Add an item below or choose Use with Company in a sales or invoice starter.",14.,muted,662.);
        }
        for (i,r) in rows.iter().enumerate().skip(f.page*4).take(4){
            let yy=124.+54.*(i%4) as f64;
            label(out,28.,yy,&format!("{}   ·   {}",r["client"].as_str().unwrap_or(""),r["title"].as_str().unwrap_or("")),15.,ink,326.);
            label(out,28.,yy+20.,r["detail"].as_str().unwrap_or(""),13.,muted,326.);
            if review {
                let impact=&r["impact"];
                label(out,359.,yy,impact["display"].as_str().unwrap_or("—"),14.,ink,130.);
                label(out,359.,yy+20.,impact["label"].as_str().unwrap_or("Verify"),13.,muted,130.);
            }else{
                label(out,359.,yy+7.,&format!("${:.2}",r["cents"].as_f64().unwrap_or(0.)/100.),14.,ink,123.);
            }
            let title=match r["step"].as_str(){Some("inspect") if f.board["builder"]==true && r["code"]=="missing_project"=>"Create project",
                Some("inspect") if f.board["builder"]==true && r["code"]=="missing_owner"=>"Assign owner",
                Some("inspect")=>if r["tab"]=="invoices"{"View invoice"}else{"View deal"},Some("win")=>if r["detail"]=="won"{"Assign project"}else{"Win & assign"},Some("deliver")=>"Confirm delivery",Some("pay")=>"Record payment",_=>""};
            let billing=match r["billing_step"].as_str(){
                Some("match_invoice")=>"Compare",Some("create_invoice")=>"Invoice",Some("follow_up")=>"Follow up",_=>""
            };
            if review && f.board["builder"]==true && !billing.is_empty(){
                button(out,494.,yy,74.,"View",Action::FlowStart(i),false);
                button(out,576.,yy,116.,billing,Action::FlowBilling(i),true);
            }else if (review || f.board["builder"]==true) && !title.is_empty(){button(out,494.,yy,198.,title,Action::FlowStart(i),true);}
        }
        if f.page>0{button(out,28.,339.,107.,"Previous",Action::FlowPage(f.page-1),false);}
        if (f.page+1)*4<rows.len(){button(out,150.,339.,100.,"Next",Action::FlowPage(f.page+1),false);}
        if review {
            button(out,28.,419.,110.,"Refresh",Action::FlowTab("checks"),false);
            if let Some(first)=rows.get(f.page*4){
                let cue=if f.page==0{"Start here"}else{"First on this page"};
                let next=first["impact"]["next"].as_str().unwrap_or("");
                label(out,154.,417.,&format!("{cue} · {next}"),13.,ink,541.);
                label(out,154.,438.,"Conflicts first, then billing, unpaid balances and assignments. Largest in each group first.",12.,muted,541.);
            }
        }else if sample{
            label(out,28.,422.,"Practice only   ·   Nothing leaves this example. Your company stays unchanged.",14.,good,661.);
        }else{
        button(out,28.,419.,128.,"Company",Action::Open,false);
        button(out,168.,419.,105.,"Refresh",Action::FlowTab(f.tab),false);
        if f.board["builder"]==true{button(out,285.,419.,198.,"Import table or CSV",Action::FlowMap,false);}
        if f.board["owner"]==true{button(out,494.,419.,198.,if sale{"Add deal"}else{"Add invoice"},Action::FlowNew(if sale{Area::Sales}else{Area::Invoices}),false);}
        }
    }
}
