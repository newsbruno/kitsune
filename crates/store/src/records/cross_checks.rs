//! Read-only checks over the same bounded snapshot as Live work.
//! A contact name or matching amount is never enough to establish a link.
use super::*;

fn money(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

// Values are integer cents. Keep comparisons, balances and deal context separate.
pub(super) fn usd(cents: i64) -> String {
    let mut digits = (cents / 100).to_string();
    let mut i = digits.len();
    while i > 3 { i -= 3; digits.insert(i, ','); }
    format!("${digits}.{:02}", cents % 100)
}

fn prioritize(checks: &mut [J]) -> Result<J, Reject> {
    let mut totals = BTreeMap::<&str,i64>::new();
    for key in ["invoice_below", "invoice_above", "closed_deal", "open_balance", "assignment_deal"] {
        totals.insert(key,0);
    }
    for item in checks.iter_mut() {
        let deal = item["cents"].as_i64().filter(|v| *v > 0);
        let invoice = item["invoice_cents"].as_i64().filter(|v| *v > 0);
        let problem = item["code"].as_str().unwrap_or_default();
        let (tier, basis, amount, label, reason) = match (problem,deal,invoice) {
            ("amount_mismatch",Some(d),Some(i)) if i < d =>
                (1,"invoice_below",Some(d-i),"Below deal","Compare the invoice with the agreed price before billing more."),
            ("amount_mismatch",Some(d),Some(i)) if i > d =>
                (1,"invoice_above",Some(i-d),"Above deal","Check changes to the agreed price before requesting payment."),
            ("closed_without_invoice",Some(d),_) =>
                (2,"closed_deal",Some(d),"Deal value","Check billing terms and other invoice sources before creating a bill."),
            ("open_balance",Some(d),Some(i)) if d == i && item["reminder_saved"]==true =>
                (5,"open_balance",Some(i),"Unpaid","Reminder saved. Record payment only after confirming receipt."),
            ("open_balance",Some(d),Some(i)) if d == i =>
                (3,"open_balance",Some(i),"Unpaid","Check the due date and receipts before following up."),
            ("missing_owner",Some(d),_) =>
                (4,"assignment_deal",Some(d),"Deal value","Confirm who owns this project before delivery."),
            ("missing_project",Some(d),_) =>
                (4,"assignment_deal",Some(d),"Deal value","Check for existing work before assigning a new project."),
            _ => (0,"unverified",None,"Verify","Resolve conflicting or incomplete records before relying on the amount."),
        };
        if let Some(n) = amount {
            let sum = totals.get_mut(basis).unwrap();
            *sum = sum.checked_add(n).ok_or_else(|| invalid("Review total exceeds the supported range."))?;
        }
        item["impact"] = json!({"tier":tier,"basis":basis,"cents":amount,"label":label,
            "display":amount.map(usd).unwrap_or_else(||"—".to_string()),"next":reason});
    }
    checks.sort_by(|a,b| {
        let (x,y)=(&a["impact"],&b["impact"]);
        x["tier"].as_i64().cmp(&y["tier"].as_i64())
            .then_with(||y["cents"].as_i64().cmp(&x["cents"].as_i64()))
            .then_with(||a["id"].as_str().cmp(&b["id"].as_str()))
    });
    Ok(json!(totals))
}

// A saved follow-up still counts as unpaid, but needs no second prompt.
fn priority(checks:&[J])->J {
    let mut pending=checks.iter().filter(|c|c["reminder_saved"]!=true);
    let Some(first)=pending.next() else{return J::Null};
    let impact=&first["impact"];
    let money=impact["display"].as_str().unwrap_or("—");
    let headline=match impact["basis"].as_str() {
        Some("invoice_above")=>format!("Check invoice · {money} above deal"),
        Some("invoice_below")=>format!("Check invoice · {money} below deal"),
        Some("closed_deal")=>format!("Check billing · {money} deal"),
        Some("open_balance")=>format!("Check payment · {money} unpaid"),
        Some("assignment_deal") if first["code"]=="missing_owner"=>format!("Assign owner · {money} deal"),
        Some("assignment_deal")=>format!("Check project · {money} deal"),
        _=>"Verify linked records".to_owned(),
    };
    json!({"count":1+pending.count(),"id":first["id"],"code":first["code"],
        "headline":headline,"client":first["client"],"next":impact["next"],"basis":impact["basis"],"cents":impact["cents"]})
}

pub(super) fn attach(board: &mut J, rows: &Rows) -> Result<(), Reject> {
    let mut links = BTreeMap::new();
    let mut shared = BTreeSet::new();
    let mut by_deal = BTreeMap::new();
    for h in values(rows, "handoff") {
        let f = &h["fields"];
        for field in ["deal", "project", "invoice"] {
            if let Some(id) = f[field].as_str() {
                if links.insert((field,id),h).is_some() { shared.insert((field,id)); }
            }
        }
        if let Some(id) = f["deal"].as_str() { by_deal.insert(id,h); }
    }
    let mut checks = Vec::new();
    let mut conflicts = BTreeSet::new();
    for sale in board["sales"].as_array_mut().unwrap() {
        let id = sale["id"].as_str().ok_or_else(|| invalid("Missing deal ID"))?;
        let deal = &lookup(rows,"deal",&sale["id"])?["fields"];
        let won = deal["stage"] == "won";
        let mut check = json!({"id":id,"client":sale["client"],"title":sale["title"],
            "cents":sale["cents"],"tab":"sales","target":id,"step":"inspect"});
        let (rank,code,detail) = if let Some(h) = by_deal.get(id) {
            let link = &h["fields"];
            let project = &lookup(rows,"project",&link["project"])?["fields"];
            check["project"] = link["project"].clone();
            check["invoice"] = link["invoice"].clone();
            let ambiguous = ["deal","project","invoice"].iter().any(|&k|
                link[k].as_str().is_some_and(|v| shared.contains(&(k,v))));
            if ambiguous || h["id"]!=sale["id"] {
                (0,"ambiguous_link","Check conflicting record links".into())
            } else if !won || project["client"]!=sale["client"] {
                (0,"project_mismatch","Check the deal and project details".into())
            } else if link["invoice"].is_null() {
                if project["open"] == false {
                    if deal["cents"].as_i64().is_some_and(|n|n>0) {
                        check["billing_step"]=json!("create_invoice");
                        check["receipt"]=link["receipt"].clone();
                    }
                    (1,"closed_without_invoice","Closed project · no linked invoice".into())
                } else if sale["owner"].as_str().is_none_or(|s|s.trim().is_empty()) {
                    (1,"missing_owner","Open project · no active owner".into())
                } else { continue }
            } else {
                let bill = &lookup(rows,"invoice",&link["invoice"])?["fields"];
                let number = text(&bill["title"])?;
                check["invoice_title"] = json!(number);
                check["invoice_cents"] = bill["cents"].clone();
                check["target"] = link["invoice"].clone();
                check["tab"] = json!("invoices");
                let amount = bill["cents"].as_i64().filter(|v| *v>0);
                if bill["client"]!=sale["client"] {
                    (0,"client_mismatch",format!("{number} · client differs from deal"))
                } else if amount.is_none() || amount!=deal["cents"].as_i64() {
                    if bill["open"]==true && project["open"]==false && amount.is_some()
                        && deal["cents"].as_i64().is_some_and(|n|n>0)
                        && text(&link["receipt"]).is_ok() {
                        check["billing_step"]=json!("match_invoice");
                    }
                    (0,"amount_mismatch",format!("{number} · check invoice amount"))
                } else if project["open"]!=false || link["receipt"].as_str().is_none_or(|s|s.trim().is_empty()){
                    (0,"delivery_gap",format!("{number} · verify delivery evidence"))
                } else if bill["open"]==true {
                    let saved=values(rows,"reminder").any(|r|r["fields"]["active"]==true && r["fields"]["invoice"]==link["invoice"]);
                    check["reminder_saved"]=json!(saved);
                    if !saved {check["billing_step"]=json!("follow_up");}
                    let state=if saved{"follow-up saved, payment open"}else{"delivered, payment open"};
                    (3,"open_balance",format!("{number} · {state}"))
                } else {continue}
            }
        } else if won {
            (2,"missing_project","Won deal · no linked project".into())
        } else { continue };
        if rank<=1 {
            sale["step"]=json!("");
            if let Some(number)=check["invoice"].as_str(){conflicts.insert(number.to_owned());}
        }
        check["code"]=json!(code);
        check["detail"]=json!(detail);
        checks.push(check);
    }
    for bill in board["invoices"].as_array_mut().unwrap() {
        if bill["id"].as_str().is_some_and(|id|conflicts.contains(id)){
            bill["step"]=json!("");
            bill["detail"]=json!("Review linked records first");
        }
    }
    board["review_totals_cents"]=prioritize(&mut checks)?;
    let balances=board["review_totals_cents"]["open_balance"].as_i64().unwrap();
    board["priority"]=priority(&checks);
    board["checks"]=J::Array(checks);
    board["delivered_open_cents"]=json!(balances);
    board["delivered_open_usd"]=json!(money(balances));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(db:&mut Store, mut command:J) {
        command["at"]=json!(db.record_cursor().unwrap());
        let plan=db.live_plan(&command).unwrap();
        db.record_write(&plan["request"],false).unwrap();
    }

    fn fixture()->(Store,J) {
        let mut db=Store::memory(None).unwrap();
        apply(&mut db,json!({"step":"sales","company":"Studio","rows":[
            {"client":"Cedar","title":"Website","stage":2,"usd":123.45},
            {"client":"Cedar","title":"Campaign","stage":2,"usd":123.45},
            {"client":"Cedar","title":"Still negotiating","stage":1,"usd":123.45}
        ]}));
        let board=db.live_board().unwrap();
        assert_eq!(board["checks"].as_array().unwrap().len(),2);
        let id=board["checks"][0]["id"].clone();
        apply(&mut db,json!({"step":"win","id":id,"owner":"Ana","hours":12}));
        let ready=db.live_board().unwrap();
        assert_eq!(ready["checks"].as_array().unwrap().len(),1);
        assert_ne!(ready["checks"][0]["id"],id);
        (db,id)
    }

    #[test]
    fn same_client_and_value_do_not_link_unrelated_invoices() {
        let (mut db,id)=fixture();
        apply(&mut db,json!({"step":"invoices","rows":[{"client":"Cedar","title":"Unrelated","stage":0,"usd":123.45}]}));
        assert_eq!(db.live_board().unwrap()["delivered_open_cents"],0);
        apply(&mut db,json!({"step":"deliver","id":id,"receipt":"Approved","number":"INV-1"}));
        let at=db.record_cursor().unwrap();
        let board=db.live_board().unwrap();
        assert_eq!(board["delivered_open_cents"],12345);
        assert_eq!(board["checks"][1]["code"],"missing_project");
        let open=&board["checks"][0];
        assert_eq!(open["id"],id);
        assert_eq!(open["invoice_title"],"INV-1");
        assert_eq!(db.record_cursor().unwrap(),at);
        apply(&mut db,json!({"step":"pay","id":open["target"]}));
        let updated=db.live_board().unwrap();
        assert_eq!(updated["checks"].as_array().unwrap().len(),1);
        assert_eq!(updated["delivered_open_cents"],0);
    }

    #[test]
    fn inconsistent_delivery_is_excluded_and_ranked_before_normal_work() {
        let (mut db,id)=fixture();
        apply(&mut db,json!({"step":"deliver","id":id,"receipt":"Approved","number":"INV-2"}));
        let baseline=db.live_board().unwrap();
        for (kind,key,value,code) in [
            ("invoice","cents",json!(12000),"amount_mismatch"),
            ("invoice","client",json!("Other"),"client_mismatch"),
            ("project","open",json!(true),"delivery_gap"),
            ("handoff","receipt",json!(""),"delivery_gap"),
            ("project","client",json!("Other"),"project_mismatch")
        ] {
            let mut rows=snapshot(&db.db).unwrap();
            rows.get_mut(kind).unwrap().values_mut().next().unwrap()["fields"][key]=value;
            let mut board=baseline.clone();
            attach(&mut board,&rows).unwrap();
            assert_eq!(board["checks"][0]["code"],code);
            assert_eq!(board["invoices"][0]["step"],"");
            assert_eq!(board["delivered_open_cents"],0);
        }
    }

    #[test]
    fn only_unassigned_or_closed_work_appears_before_invoicing() {
        let (db,_)=fixture();
        for (open,code) in [(true,"missing_owner"),(false,"closed_without_invoice")] {
            let mut rows=snapshot(&db.db).unwrap();
            rows.get_mut("project").unwrap().values_mut().next().unwrap()["fields"]["open"]=json!(open);
            let mut board=db.live_board().unwrap();
            let sale=board["sales"].as_array_mut().unwrap().iter_mut().find(|s|s["project"].is_string()).unwrap();
            sale["owner"]=J::Null;
            attach(&mut board,&rows).unwrap();
            assert!(board["checks"].as_array().unwrap().iter().any(|row|row["code"]==code));
            assert_eq!(board["delivered_open_cents"],0);
        }
    }

    #[test]
    fn rank_by_evidence_then_amount_without_netting_differences() {
        let mut items=vec![
            json!({"id":"sale","code":"missing_project","cents":900000}),
            json!({"id":"balance","code":"open_balance","cents":123456,"invoice_cents":123456}),
            json!({"id":"large","code":"open_balance","cents":200000,"invoice_cents":200000}),
            json!({"id":"below","code":"amount_mismatch","cents":10000,"invoice_cents":8500}),
            json!({"id":"above","code":"amount_mismatch","cents":10000,"invoice_cents":12500}),
            json!({"id":"ambiguous","code":"ambiguous_link","cents":55555}),
            json!({"id":"closed","code":"closed_without_invoice","cents":83000}),
        ];
        let totals=prioritize(&mut items).unwrap();
        assert_eq!(items.iter().map(|r|r["id"].as_str().unwrap()).collect::<Vec<_>>(),
            ["ambiguous","above","below","closed","large","balance","sale"]);
        assert!(items[0]["impact"]["cents"].is_null());
        assert_eq!(items[1]["impact"]["display"],"$25.00");
        assert_eq!(items[2]["impact"]["label"],"Below deal");
        assert_eq!(items[5]["impact"]["display"],"$1,234.56");
        assert_eq!(totals,json!({"invoice_above":2500,"invoice_below":1500,"open_balance":323456,
            "closed_deal":83000,"assignment_deal":900000}));
    }

    #[test]
    fn missing_amounts_never_become_zero_and_ties_are_stable() {
        let mut checks=vec![
            json!({"id":"z","code":"missing_owner","cents":1}),
            json!({"id":"a","code":"missing_project","cents":1}),
            json!({"id":"bad","code":"amount_mismatch","cents":12000,"invoice_cents":null}),
        ];
        let totals=prioritize(&mut checks).unwrap();
        assert_eq!(checks[0]["impact"]["basis"],"unverified");
        assert_eq!(checks[1]["id"],"a");
        assert_eq!(checks[1]["impact"]["display"],"$0.01");
        assert_eq!(totals["assignment_deal"],2);
        assert_eq!(totals["invoice_below"],0);
        assert_eq!(totals["invoice_above"],0);
    }

    #[test]
    fn payment_recomputes_next_priority_and_removes_the_exact_balance(){
        let (mut db,id)=fixture();
        apply(&mut db,json!({"step":"deliver","id":id,"receipt":"Accepted","number":"INV-4"}));
        let view=db.live_board().unwrap();
        let first=&view["checks"][0];
        assert_eq!(first["impact"]["basis"],"open_balance");
        assert_eq!(view["review_totals_cents"]["open_balance"],view["delivered_open_cents"]);
        apply(&mut db,json!({"step":"pay","id":first["target"]}));
        let view=db.live_board().unwrap();
        assert_eq!(view["checks"][0]["impact"]["basis"],"assignment_deal");
        assert_eq!(view["review_totals_cents"]["open_balance"],0);
    }

    #[test]
    fn repair_assignment_requires_confirmation_and_preserves_project(){
        let (mut db,id)=fixture();
        let rows=snapshot(&db.db).unwrap();
        let assignment=values(&rows,"assignment").next().unwrap();
        let command=json!({"step":"assign_owner","id":id,"owner":"Lee","at":db.record_cursor().unwrap()});
        assert!(db.live_plan(&command).is_err());
        let change=json!({"at":db.record_cursor().unwrap(),"request_id":"release_owner",
            "company":workspace::identity(&db.db).unwrap(),"reason":"Owner left the project.",
            "ops":[patch(assignment,json!({"active":false}))]});
        db.record_write(&change,false).unwrap();
        let before=db.live_board().unwrap();
        assert!(before["checks"].as_array().unwrap().iter().any(|r|r["code"]=="missing_owner"));
        let mut input=command;
        input["at"]=before["at"].clone();
        let preview=db.live_plan(&input).unwrap();
        assert_eq!(preview["request"]["ops"].as_array().unwrap().len(),1);
        assert_eq!(db.live_board().unwrap(),before);
        let competing=db.live_plan(&input).unwrap();
        db.record_write(&preview["request"],false).unwrap();
        assert!(db.record_write(&competing["request"],false).is_err());
        let after=db.live_board().unwrap();
        assert_eq!(after["checks"].as_array().unwrap().len(),1);
        let sale=after["sales"].as_array().unwrap().iter().find(|s|s["id"]==id).unwrap();
        assert_eq!(sale["owner"],"Lee");
        assert_eq!(sale["step"],"deliver");
        let saved=snapshot(&db.db).unwrap();
        for kind in ["deal","project","handoff","invoice"]{assert_eq!(saved.get(kind),rows.get(kind));}
    }

    #[test]
    fn repair_missing_project_keeps_won_deal_unchanged(){
        let (mut db,_)=fixture();
        let board=db.live_board().unwrap();
        let before=snapshot(&db.db).unwrap();
        let mut input=json!({"step":"win","id":board["checks"][0]["id"],"owner":"Morgan","hours":10,"at":board["at"]});
        let plan=db.live_plan(&input).unwrap();
        assert_eq!(plan["request"]["ops"].as_array().unwrap().len(),3);
        db.record_write(&plan["request"],false).unwrap();
        input["at"]=json!(db.record_cursor().unwrap());
        assert!(db.live_plan(&input).is_err());
        assert_eq!(db.live_board().unwrap()["checks"],json!([]));
        assert_eq!(snapshot(&db.db).unwrap().get("deal"),before.get("deal"));
    }

    fn change(db:&mut Store,kind:&str,fields:J){
        let rows=snapshot(&db.db).unwrap();
        let row=values(&rows,kind).next().unwrap();
        let at=db.record_cursor().unwrap();
        db.record_write(&json!({"at":at,"request_id":format!("change_{at}"),
            "ops":[patch(row,fields)]}),false).unwrap();
    }

    #[test]
    fn invoice_correction_is_previewed_and_rejects_stale_or_paid_bills(){
        let (mut db,id)=fixture();
        apply(&mut db,json!({"step":"deliver","id":id,"receipt":"Accepted","number":"INV-13"}));
        for price in [8000,14000]{
            change(&mut db,"invoice",json!({"cents":price}));
            let before=db.live_board().unwrap();
            assert_eq!(before["checks"][0]["billing_step"],"match_invoice");
            let cmd=json!({"at":before["at"],"id":id,"step":"match_invoice"});
            let plan=db.live_plan(&cmd).unwrap();
            assert_eq!(db.live_board().unwrap(),before);
            assert_eq!(plan["request"]["ops"].as_array().unwrap().len(),1);
            db.record_write(&plan["request"],false).unwrap();
            assert_eq!(db.live_board().unwrap()["delivered_open_cents"],12345);
        }
        change(&mut db,"invoice",json!({"cents":8000}));
        let mut cmd=json!({"at":db.record_cursor().unwrap(),"step":"match_invoice","id":id});
        let plan=db.live_plan(&cmd).unwrap();
        change(&mut db,"invoice",json!({"open":false}));
        assert!(db.record_write(&plan["request"],false).is_err());
        cmd["at"]=json!(db.record_cursor().unwrap());
        assert!(db.live_plan(&cmd).is_err());
    }

    #[test]
    fn closed_work_requires_evidence_and_unique_invoice_number(){
        let (mut db,id)=fixture();
        change(&mut db,"project",json!({"open":false}));
        change(&mut db,"handoff",json!({"receipt":"Approved"}));
        apply(&mut db,json!({"step":"invoices","rows":[{"client":"Other","title":"INV-2","stage":0,"usd":1}]}));
        let mut cmd=json!({"at":db.record_cursor().unwrap(),"step":"create_invoice","id":id,"number":"INV-3","receipt":""});
        assert!(db.live_plan(&cmd).is_err());
        cmd["receipt"]=json!("Different");
        assert!(db.live_plan(&cmd).is_err());
        cmd["receipt"]=json!("Approved");
        cmd["number"]=json!("inv-2");
        assert!(db.live_plan(&cmd).is_err());
        cmd["number"]=json!("INV-3");
        apply(&mut db,cmd.clone());
        let board=db.live_board().unwrap();
        assert_eq!(board["delivered_open_cents"],12345);
        assert_eq!(board["checks"][0]["invoice_title"],"INV-3");
        cmd["at"]=board["at"].clone();
        assert!(db.live_plan(&cmd).is_err());
    }

    #[test]
    fn local_follow_up_is_unique_and_closes_on_payment(){
        let (mut db,id)=fixture();
        apply(&mut db,json!({"step":"deliver","id":id,"receipt":"Approved","number":"INV-4"}));
        let mut cmd=json!({"step":"follow_up","id":id});
        apply(&mut db,cmd.clone());
        let board=db.live_board().unwrap();
        assert_eq!(board["delivered_open_cents"],12345);
        cmd["at"]=board["at"].clone();
        assert!(db.live_plan(&cmd).is_err());
        assert_eq!(board["checks"][0]["code"],"missing_project");
        let saved=board["checks"].as_array().unwrap().iter().find(|r|r["id"]==id).unwrap();
        assert_eq!(saved["reminder_saved"],true);
        apply(&mut db,json!({"step":"pay","id":saved["target"]}));
        let rows=snapshot(&db.db).unwrap();
        assert_eq!(values(&rows,"reminder").next().unwrap()["fields"]["active"],false);
        cmd["at"]=json!(db.record_cursor().unwrap());
        assert!(db.live_plan(&cmd).is_err());
    }

    #[test]
    fn priority_moves_on_after_reminder_without_hiding_unpaid_value(){
        let (mut db,id)=fixture();
        apply(&mut db,json!({"step":"deliver","id":id,"receipt":"Accepted","number":"INV-10"}));
        let before=db.live_board().unwrap();
        assert_eq!(before["priority"]["headline"],"Check payment · $123.45 unpaid");
        assert_eq!(before["priority"]["count"],2);
        apply(&mut db,json!({"step":"follow_up","id":id}));
        let after=db.live_board().unwrap();
        assert_eq!(after["priority"]["code"],"missing_project");
        assert_eq!(after["priority"]["count"],1);
        assert_eq!(after["priority"]["id"],after["checks"][0]["id"]);
        apply(&mut db,json!({"step":"win","id":after["priority"]["id"],"owner":"Kim","hours":10}));
        let done=db.live_board().unwrap();
        assert!(done["priority"].is_null());
        assert_eq!(done["checks"][0]["id"],id);
        assert_eq!(done["delivered_open_cents"],12345);
    }

    #[test]
    fn priority_uses_verified_difference_and_omits_unreliable_amounts(){
        let mut checks=vec![json!({"id":"a","code":"amount_mismatch","cents":10000,"invoice_cents":8000})];
        prioritize(&mut checks).unwrap();
        assert_eq!(priority(&checks)["headline"],"Check invoice · $20.00 below deal");
        checks.push(json!({"id":"b","code":"ambiguous_link","cents":90000}));
        prioritize(&mut checks).unwrap();
        assert_eq!(priority(&checks)["headline"],"Verify linked records");
        assert!(priority(&checks)["cents"].is_null());
    }
}
