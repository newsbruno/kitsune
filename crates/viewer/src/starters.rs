//! Starter cards are projected into the stock home. Opening one builds an
//! independent, editable space in a single commit, including its home card.
use super::*;
use serde_json::Map;
type Nodes=Map<String,J>;

struct Starter {
    key:&'static str, title:&'static str, question:&'static str,
    hint:&'static str,
}
const SET:[Starter;4]=[
    Starter{key:"invoices",title:"Unpaid invoices",question:"Which invoices still need a reminder?",hint:"Click a status to move from Unpaid to Reminded to Paid. Nothing is sent."},
    Starter{key:"pipeline",title:"Sales follow-ups",question:"Which leads should I contact next?",hint:"Click a stage to move a lead from New through Contacted to Won or Lost."},
    Starter{key:"payday",title:"Payday planner",question:"Can I cover my bills until payday?",hint:"Click any number and press Return. Try increasing the unexpected expense."},
    Starter{key:"quote",title:"Quote calculator",question:"Will this job still earn a profit?",hint:"Edit the hours, costs or quote. See what happens if the job takes longer."},
];

/// Whole applications Kitsune built from one written request (evals/results/cost), to open and use at once.
/// Their data is made up, and its dates move with the calendar, so a copy opened next year still has a "this week".
struct Example { key:&'static str, title:&'static str, what:&'static str, hint:&'static str, file:&'static str, light:&'static [u8], dark:&'static [u8] }
macro_rules! example {
    ($key:literal,$title:literal,$what:literal,$hint:literal)=>{Example{key:$key,title:$title,what:$what,hint:$hint,
        file:include_str!(concat!("examples/",$key,".json")),
        light:include_bytes!(concat!("examples/",$key,"-light.png")),dark:include_bytes!(concat!("examples/",$key,"-dark.png"))}};
}
const EXAMPLES:[Example;4]=[
    example!("crm","CRM","Keep track of clients, deals and who to call next.","open Pipeline and move a deal to its next stage"),
    example!("helpdesk","Support desk","Answer customers before their deadline passes.","open a ticket and write a reply"),
    example!("expenses","Expenses","Send in expenses, approve them and watch the budget.","approve the expense on the right and watch its history grow"),
    example!("agency","Projects and invoices","Run clients, projects, hours and invoices in one place.","open Work, tick off a task, then go back to the Overview"),
];

/// The pictures on the example cards, by the name the cards use.
pub fn pictures()->impl Iterator<Item=(String,&'static [u8])>{
    EXAMPLES.iter().flat_map(|x|[(format!("kit_example_{}_light",x.key),x.light),(format!("kit_example_{}_dark",x.key),x.dark)])
}

/// Every date in an example's records, moved by as many days as have passed since it was made.
fn moved(v:&mut J,days:i64){
    match v {
        J::Array(list)=>list.iter_mut().for_each(|x|moved(x,days)),
        J::String(t) if t.len()==10=>if let Some(d)=medium_kernel::date::parse(t){*t=medium_kernel::date::iso(d+days);},
        _=>{}
    }
}

/// The stock home as the window shows it: the kitsune over one question, the prompt (where the window
/// draws its dock), then the person's own applications, whole examples to open, and small tools to start from. The stored home is
/// not changed; a home the person has rebuilt is shown as it is.
pub fn home(nodes:&Nodes,compact:bool,light:bool)->Option<Nodes>{
    if !nodes.contains_key("apps_head") || !nodes.contains_key("guide_step") ||
        nodes.keys().any(|k|k.starts_with("kit_start_")) {return None}
    let mut copy=Map::new();
    let quiet=json!(["if",["hover"],["raised"],["surface"]]);
    let wide=json!(["min",1012,["-",["window","w"],96]]);
    // the room inside one of four cards
    let inner=json!(["-",["/",["-",wide,36],4],28]);
    let old=|id:&str|matches!(id,"plan_card"|"orbit_card"|"studio_card");
    let others=nodes.iter().any(|(id,n)|n["in"]=="examples" && !old(id));
    for (id,node) in nodes{
        if id=="title" {
            // the window draws the kitsune here, alive
            let side=if compact{58}else{104};
            copy.insert("kit_logo".into(),json!({"kind":"group","in":"hero","layout":"row","w":side,"h":side}));
            copy.insert("kit_logo_gap".into(),json!({"kind":"group","in":"hero","layout":"row","w":10,"h":if compact{0}else{6}}));
        }
        let mut entry=node.clone();
        if compact {
            match id.as_str() {
"hero_gap"|"hero_space"|"hero_end"=>entry["show"]=json!(false),
                _=>{}
            }
        }
        match id.as_str() {
            // Settings, top right, holds what the page's own top row did
            "brand"|"workshop_door"|"company_door"|"company_gap"|"lede"|"offline"=>entry["show"]=json!(false),
            "top"=>entry["h"]=json!(if compact{40}else{52}),
            "title"=>{
                if node["text"]=="Turn your work into an app"{entry["text"]=json!("What do you want to build?");}
                entry["size"]=json!(if compact{27}else{36});
            }
            "hero"=>entry["gap"]=json!(if compact{8}else{14}),
            // the prompt is the window's dock, drawn over this box at the same size
            "ask_box"=>{
                entry["h"]=json!(DOCK_OPEN);
                entry["color"]=json!(["line"]);
            }
            "ask_card"=>{
                entry["h"]=json!(DOCK_OPEN-2.);
                entry["pad"]=json!(22);
                entry["fill"]=json!(["surface"]);
                entry["color"]=json!(["surface"]);
            }
            // the two ways in under the prompt, as quiet as the cards below
            "guided"|"sample"=>{
                entry["fill"]=quiet.clone();
                entry["color"]=json!(["line"]);
                entry["pad"]=json!(10);
            }
            "guided_text"|"sample_text"=>{
                entry["color"]=json!(["ink"]);
                entry["weight"]=json!(500);
                entry["size"]=json!(12.5);
            }
            // the engine's first examples gave way to whole applications; cards someone else put there stay
            "examples_head"|"examples" if !others=>entry["show"]=json!(false),
            card if old(card) && node["in"]=="examples"=>entry["show"]=json!(false),
            "examples_title"=>{
                entry["text"]=json!("More to open");
                entry["size"]=json!(12);
                entry["color"]=json!(["ink3"]);
            }
            _=>{}
        }
        // what the stock prompt drew inside itself is the dock's to draw; scrolled out from under the dock,
        // the box is a quiet place to click
        let mut up=node["in"].as_str();
        for _ in 0..5 {
            match up {
                Some("ask_card"|"ask_foot")=>{entry["show"]=json!(false);break}
                Some(g)=>up=nodes.get(g).and_then(|n|n["in"].as_str()),
                None=>break,
            }
        }
        if id=="ask_foot"{entry["show"]=json!(false);}
        copy.insert(id.clone(),entry);
        // under the person's own applications: whole examples first, then the small tools
        if id=="apps_end" {
            let head=|copy:&mut Nodes,key:&str,title:&str,note:&str|{
                copy.insert(format!("{key}_head"),json!({"kind":"group","in":"home_in","layout":"row","w":wide,"h":34,"align":"center","gap":10}));
                copy.insert(format!("{key}_label"),json!({"kind":"text","in":format!("{key}_head"),"text":title,"size":12,"weight":600,"color":["ink2"]}));
                copy.insert(format!("{key}_note"),json!({"kind":"text","in":format!("{key}_head"),"text":note,"size":12,"color":["ink3"]}));
                copy.insert(format!("{key}_grid"),json!({"kind":"group","in":"home_in","layout":"grid","cols":4,"gap":12,"w":wide}));
            };
            // one that was opened is among the person's own applications now; deleted there, it is back here
            let fresh:Vec<&Example>=EXAMPLES.iter().filter(|x|!nodes.contains_key(&format!("example_{}_card",x.key))).collect();
            if !fresh.is_empty(){head(&mut copy,"kit_example","Examples","Finished apps with made-up data. Open one, click around, then ask for a change.");}
            for x in fresh {
                let card=format!("kit_example_{}",x.key);
                copy.insert(card.clone(),json!({"kind":"group","in":"kit_example_grid","layout":"column","gap":9,"pad":14,"radius":8,
                    "action":["go","origin"],"label":format!("open {}",x.title),"fill":quiet,"color":["line"],"width":1}));
                copy.insert(format!("{card}_picture"),json!({"kind":"image","in":card,"src":format!("{card}_{}",if light{"light"}else{"dark"}),"w":inner,"h":["*",0.62,inner],"radius":5}));
                copy.insert(format!("{card}_title"),json!({"kind":"text","in":card,"text":x.title,"size":15,"weight":600,"color":["ink"],"w":inner}));
                copy.insert(format!("{card}_what"),json!({"kind":"text","in":card,"text":x.what,"size":12.5,"color":["ink2"],"w":inner}));
            }
            copy.insert("kit_example_end".into(),json!({"kind":"group","in":"home_in","layout":"row","h":20,"w":1}));
            head(&mut copy,"kit_start","Small tools","One question each. Start with sample data, or empty with your own.");
            for s in &SET {
                let card=format!("kit_start_{}",s.key);
                copy.insert(card.clone(),json!({"kind":"group","in":"kit_start_grid","layout":"column","gap":8,"pad":14,"radius":8,
                    "action":["go","origin"],"label":s.question,"fill":quiet,"color":["line"],"width":1}));
                for (name,text,size,weight,color) in [("title",s.title,15.,600,"ink"),("question",s.question,12.5,400,"ink2")]{
                    copy.insert(format!("{card}_{name}"),json!({"kind":"text","in":card,"text":text,"size":size,"weight":weight,"color":[color],"w":inner}));
                }
                let actions=format!("{card}_choices");
                copy.insert(actions.clone(),json!({"kind":"group","in":card,"layout":"row","align":"center","gap":13}));
                copy.insert(format!("{card}_sample"),json!({"kind":"text","in":actions,"text":"Try sample  →","size":12.5,"weight":600,"color":["ink"]}));
                copy.insert(format!("{card}_blank"),json!({"kind":"text","in":actions,"text":"Start blank","size":12.5,"weight":500,"color":["ink2"],"action":["go","origin"]}));
            }
            copy.insert("kit_start_end".into(),json!({"kind":"group","in":"home_in","layout":"row","h":20,"w":1}));
        }
        if id=="ask_card"{
            copy.insert("kit_ask_hint".into(),json!({"kind":"text","in":"ask_card","text":"Tell Kitsune what you want to build…","size":15.5,"color":["ink3"]}));
        }
    }
    Some(copy)
}

impl App{
    /// Opens the person's own copy of an example, making it the first time.
    fn open_example(&mut self,x:&Example){
        let space=format!("example_{}",x.key);
        if !self.world.spaces.contains_key(&space) {
            let Ok(mut doc)=serde_json::from_str::<J>(x.file) else{return};
            let days=doc["made"].as_str().and_then(medium_kernel::date::parse).map_or(0,|d|medium_kernel::date::today()-d);
            let mut ops=vec![json!({"op":"space","space":space})];
            for (id,node) in doc["nodes"].as_object_mut().into_iter().flatten() {
                if node["kind"]=="state"{moved(&mut node["value"],days);}
                ops.push(json!({"op":"create","space":space,"id":id,"node":node.take()}));
            }
            let home=self.world.space("origin").unwrap();
            if !home.contains_key(&format!("{space}_card")){
                ops.extend(medium_store::extra::home_card_ops(&space,x.title,"example",x.what));
                if let Some(count)=home.get("made").and_then(|n|n["value"].as_f64()){
                    ops.push(json!({"op":"patch","space":"origin","id":"made","fields":{"value":count+1.}}));
                }
            }
            self.commit(ops);
        }
        if self.world.spaces.contains_key(&space){
            self.asking=None;
            self.arrive(space);
            self.say(format!("This copy is yours, and the data is made up. Try this: {}.",x.hint));
        }
    }

    pub(super) fn open_starter(&mut self,id:&str)->bool{
        let example=EXAMPLES.iter().find(|x|id==format!("kit_example_{}",x.key));
        if let (Some(x),true,"",true)=(example,self.space=="origin",self.asking.as_deref().unwrap_or(""),self.attached.is_empty()){
            self.open_example(x);
            return true
        }
        if example.is_some(){
            self.say("Finish your current request or press Escape before opening an example.");
            return true
        }
        let Some(s)=SET.iter().find(|s|id==format!("kit_start_{}",s.key)||id==format!("kit_start_{}_blank",s.key)) else{return false};
        if self.space!="origin" || !self.asking.as_deref().unwrap_or("").is_empty() || !self.attached.is_empty(){
            self.say("Finish your current request or press Escape before opening a starter.");
            return true
        }
        let home=self.world.space("origin").unwrap();
        if home.contains_key(id){return false}
        let number=(1..).find(|i|{
            let key=format!("{}_{}",s.key,i);
            !self.world.spaces.contains_key(&key) && !home.contains_key(&format!("{key}_card"))
        }).unwrap();
        let space=format!("{}_{}",s.key,number);
        let blank=id.ends_with("_blank");
        let title=if number==1{s.title.to_owned()}else{format!("{} {number}",s.title)};
        let mut ops=vec![json!({"op":"space","space":space})];
        for (key,node) in s.nodes(blank) {
            ops.push(json!({"op":"create","space":space,"id":key,"node":node}));
        }
        ops.extend(medium_store::extra::home_card_ops(&space,&title,if blank{"personal"}else{"sample"},s.question));
        if let Some(count)=home.get("made").and_then(|n|n["value"].as_f64()){
            ops.push(json!({"op":"patch","space":"origin","id":"made","fields":{"value":count+1.}}));
        }
        self.commit(ops);
        if self.world.spaces.contains_key(&space){
            self.asking=None;
            self.arrive(space);
        }
        true
    }
}

fn field(name:&str)->J{json!(["@",name,"value"])}
fn cash(value:J)->J{json!(["cat","$ ",["fmt",value,2]])}
fn label(parent:&str,text:J,size:f64,color:&str)->J{
    json!({"kind":"text","in":parent,"text":text,"size":size,"color":[color]})
}
fn input(n:&mut Nodes,parent:&str,key:&str,caption:&str,initial:J,width:f64){
    n.insert(key.into(),json!({"kind":"state","value":initial}));
    let box_id=format!("{key}_box");
    n.insert(box_id.clone(),json!({"kind":"group","in":parent,"layout":"column","w":width,"pad":10,"gap":6,"radius":8,"fill":["surface"],"color":["if",["focus"],["accent"],["line"]],"width":1}));
    n.insert(format!("{key}_caption"),label(&box_id,json!(caption),12.,"ink2"));
    n.insert(format!("{key}_input"),json!({"kind":"text","in":box_id,"edit":key,"text":["if",["eq",field(key),""],"Click to enter",field(key)],"color":["ink"],"size":16,"lines":1,"w":width-20.}));
}
fn metric(n:&mut Nodes,key:&str,caption:&str,value:J,color:&str){
    n.insert(key.into(),json!({"kind":"group","in":"metrics","layout":"column","grow":1,"pad":16,"gap":9,"radius":12,"fill":["surface"],"color":["line"],"width":1}));
    n.insert(format!("{key}_caption"),label(key,json!(caption),12.5,"ink2"));
    let mut v=label(key,value,23.,color); v["weight"]=json!(600);
    n.insert(format!("{key}_value"),v);
}

impl Starter{
    fn nodes(&self,blank:bool)->Nodes{
        let mut n=Map::new();
        n.insert("page".into(),json!({"kind":"group","x":42,"y":22,"w":816,"layout":"column","gap":14}));
        n.insert("back".into(),json!({"kind":"text","in":"page","text":"←  Home","action":["go","origin"],"size":13,"color":["ink2"]}));
        n.insert("title".into(),json!({"kind":"text","in":"page","text":self.title,"size":27,"weight":600,"color":["ink"]}));
        n.insert("tip".into(),label("page",json!(self.hint),14.,"ink2"));
        n.insert("metrics".into(),json!({"kind":"group","in":"page","layout":"row","gap":12,"w":816}));
        if matches!(self.key,"payday"|"quote"){self.calculator(&mut n,blank)}else{self.tracker(&mut n,blank)}
        n
    }

    fn calculator(&self,n:&mut Nodes,blank:bool){
        let personal=self.key=="payday";
        let entries=if personal{
            [("balance","Available today",1850),("income","Expected deposits",200),("bills","Bills due",1150),
             ("daily","Daily spending",28),("days_left","Days until payday",12),("surprise","Unexpected expense",400)]
        }else{
            [("price","Customer quote",2800),("hours","Hours of work",32),("rate","Hourly cost",45),
             ("supplies","Materials",380),("fixed_cost","Other costs",160),("extra","Extra hours",6)]
        };
        n.insert("inputs".into(),json!({"kind":"group","in":"page","layout":"grid","cols":3,"gap":12,"w":816}));
        for (key,caption,amount) in entries {input(n,"inputs",key,caption,json!(if blank{0}else{amount}),264.);}
        let (total,cost)=if personal{
            (json!(["+",field("balance"),field("income")]),json!(["+",field("bills"),["*",field("daily"),field("days_left")],field("surprise")]))
        }else{
            (field("price"),json!(["+",["*",["+",field("hours"),field("extra")],field("rate")],field("supplies"),field("fixed_cost")]))
        };
        n.insert("net".into(),json!({"kind":"state","value":["-",total,cost]}));
        metric(n,"available",if personal{"Available with deposits"}else{"Quoted price"},cash(total),"ink");
        metric(n,"required",if personal{"Planned spending"}else{"Estimated cost"},cash(cost),"ink");
        metric(n,"remaining",if personal{"Left at payday"}else{"Estimated profit"},cash(field("net")),"good");
        let loss=json!(["lt",field("net"),0]);
        n.get_mut("remaining_value").unwrap()["color"]=json!(["if",loss,["coral"],["good"]]);
        let msg=if personal{
            json!(["if",loss,"Shortfall. Adjust expenses or expected deposits to compare scenarios.","Planned expenses are covered by the amounts above."])
        }else{json!(["if",loss,"This quote is below cost. Try reducing extra hours or increasing the price.",
            ["cat","Margin at this price   ·   ",["fmt",["if",["gt",field("price"),0],["*",100,["/",field("net"),["max",0.01,field("price")]]],0],1],"%"]])};
        n.insert("result".into(),label("page",msg,15.,"ink"));
        n.insert("explain".into(),label("page",json!(if personal{"Spending includes bills, daily spending × days left, and the unexpected expense."}
            else{"Cost includes all hours × hourly cost, materials and other costs. Figures exclude taxes."}),13.,"ink2"));
    }

    fn tracker(&self,n:&mut Nodes,blank:bool){
        let sales=self.key=="pipeline";
        n.insert("kit_connect".into(),json!({"kind":"text","in":"page","text":"Use with Company  →","size":15,"weight":600,"color":["blue"],"action":["go","origin"]}));
        let demo=if blank{json!(["list"])}else if sales{
            json!(["list",["list","June Studio","Send proposal",2800,0],["list","Oak & Co","Book demo",1250,1],["list","Bloom","Review terms",960,0],["list","Hillside","Onboard",3400,2]])
        }else{
            json!(["list",["list","Atlas Design","INV-072",1800,0],["list","Harbor","INV-073",640,1],["list","Paper Mill","INV-074",970,2],["list","June Studio","INV-075",1250,0]])
        };
        n.insert("entries".into(),json!({"kind":"state","value":demo,"label":"Rows contain client, reference, amount and stage index"}));
        let open=json!(["filter",field("entries"),"r",["lt",["get",["var","r"],3],2]]);
        let sum=|rows:J|cash(json!(["sum",rows,"r",["get",["var","r"],2]]));
        metric(n,"pending",if sales{"Open leads"}else{"Unpaid invoices"},json!(["len",open]),"ink");
        metric(n,"amount_due",if sales{"Open pipeline"}else{"Outstanding"},sum(open),"ink");
        metric(n,"received",if sales{"Won"}else{"Collected"},sum(json!(["filter",field("entries"),"r",["eq",["get",["var","r"],3],2]])),"good");
        n.insert("form".into(),json!({"kind":"group","in":"page","layout":"row","align":"center","gap":10}));
        input(n,"form","client","Client",json!(""),218.);
        input(n,"form","detail",if sales{"Next step"}else{"Invoice number"},json!(""),230.);
        input(n,"form","amount","Value in USD",json!(0),158.);
        let valid=json!(["and",["ne",["trim",field("client")],""],["ne",["trim",field("detail")],""],["gt",field("amount"),0]]);
        n.insert("add".into(),json!({"kind":"group","in":"form","layout":"row","pad":14,"radius":8,"fill":["ink"],
            "action":["if",valid,["do",["set","entries",["insert",field("entries"),0,["list",field("client"),field("detail"),field("amount"),0]]],
                ["set","client",""],["set","detail",""],["set","amount",0],["set","error",""]],["set","error","Enter a client, a reference and a positive amount."]]}));
        n.insert("add_label".into(),label("add",json!(if sales{"+ Add lead"}else{"+ Add invoice"}),14.,"bg"));
        n.insert("error".into(),json!({"kind":"state","value":""}));
        n.insert("message".into(),json!({"kind":"text","in":"page","text":field("error"),"color":["coral"],"size":13,"show":["ne",field("error"),""]}));
        n.insert("list".into(),json!({"kind":"group","in":"page","w":816,"h":184,"layout":"column","scroll":true,"gap":4}));
        n.insert("row".into(),json!({"kind":"group","in":"list","layout":"row","align":"center","gap":10,"pad":10,"radius":8,"fill":["surface"],"each":field("entries")}));
        for (i,(k,width)) in [("who",220),("what",230),("value_text",160)].into_iter().enumerate(){
            let v=json!(["get",["item"],i]);
            let mut t=label("row",if i==2{cash(v)}else{v},14.,"ink");
            t["w"]=json!(width);t["lines"]=json!(1);n.insert(k.into(),t);
        }
        let stages=if sales{json!(["list","New","Contacted","Won","Lost"])}else{json!(["list","Unpaid","Reminded","Paid"])};
        n.insert("status".into(),json!({"kind":"text","in":"row","size":14,"weight":600,"color":["if",["eq",["get",["item"],3],2],["good"],["blue"]],
            "text":["cat",["get",stages,["get",["item"],3]],"  →"],
            "action":["set","entries",["put",field("entries"),["index"],["put",["item"],3,["mod",["+",["get",["item"],3],1],["len",stages]]]]]}));
        n.insert("empty".into(),json!({"kind":"text","in":"list","text":"Add your first client above to get started.","size":14,"color":["ink2"],"show":["eq",["len",field("entries")],0]}));
    }
}

#[cfg(test)]
pub(super) fn walkthrough(app:&mut App){
    let click=|app:&mut App,id:&str|{
        let p=app.proj.as_ref().unwrap();
        let b=p.bounds(p.index[id]).unwrap();
        let at=app.view()*Point::new((b[0]+b[2])/2.,(b[1]+b[3])/2.);
        app.click(at,false);
    };
    for x in &EXAMPLES {
        app.check_layout("examples",1280.,1100.,1.);
        click(app,&format!("kit_example_{}_title",x.key));
        assert_eq!(app.space,format!("example_{}",x.key),"{:?}",app.message);
        app.check_layout(&format!("example-{}",x.key),1280.,800.,1.);
        let p=app.proj.as_ref().unwrap();
        assert!(p.faults.is_empty(),"{}: {:?}",x.key,p.faults);
        // now it is among the person's own applications, and no longer offered
        app.arrive("origin".into());
        app.check_layout("examples",1280.,1100.,1.);
        let p=app.proj.as_ref().unwrap();
        assert!(!p.index.contains_key(format!("kit_example_{}",x.key).as_str()));
        assert!(p.index.contains_key(format!("example_{}_card",x.key).as_str()));
    }
    let mut v=json!(["list",["list","2026-12-31","a note of 10"],"2026-12-31"]);
    moved(&mut v,1);
    assert_eq!(v,json!(["list",["list","2027-01-01","a note of 10"],"2027-01-01"]));
    for s in &SET {
        app.check_layout("starters",1280.,1600.,1.);
        click(app,&format!("kit_start_{}_title",s.key));
        assert_eq!(app.space,format!("{}_1",s.key),"{:?}",app.message);
        app.check_layout(&format!("starter-{}",s.key),1280.,800.,1.);
        let p=app.proj.as_ref().unwrap();
        assert!(p.faults.is_empty(),"{:?}",p.faults);
        if matches!(s.key,"pipeline"|"invoices"){
            let id=p.ids.iter().find(|id|id.starts_with("status.")).unwrap().clone();
            if s.key=="invoices" {
                let press=|app:&mut App, matches:fn(&Press)->bool| {
                    app.overlays(0.);
                    let at=app.presses.iter().find(|(_,p)|matches(p)).unwrap().0.center();
                    app.mouse=at;
                    app.click(at,false);
                };
                assert!(app.suggestions.iter().any(|s|s.space==app.space && s.author=="kitsune"));
                if app.presses.iter().any(|(_,p)|matches!(p,Press::SuggestOpen)){
                    press(app,|p|matches!(p,Press::SuggestOpen));
                }
                app.check_layout("proactive-invoices",1280.,800.,1.);
                let rev=app.rev;
                press(app,|p|matches!(p,Press::Suggest(_,s) if s=="Preview this local rule"));
                assert_eq!(app.rev,rev);
                assert!(app.jobs.is_empty());
                app.check_layout("proactive-preview",1280.,800.,1.);
                press(app,|p|matches!(p,Press::Accept(_)));
                assert_eq!(app.rev,rev+1,"{:?}",app.message);
                assert_eq!(app.proj.as_ref().unwrap().get("tip","text").unwrap().text(),"No reminder yet · 2 · Check receipts");
                app.check_layout("proactive-approved",1280.,800.,1.);
            }
            click(app,&id);
            if s.key=="invoices" {
                assert_eq!(app.proj.as_ref().unwrap().get("tip","text").unwrap().text(),"No reminder yet · 1 · Check receipts");
            }
            assert_eq!(app.world.spaces[&app.space]["entries"]["value"][1][4],1);
        }else{
            let expected=if s.key=="quote"{"550"}else{"164"};
            assert_eq!(p.get("net","value").unwrap().text(),expected);
        }
        app.arrive("origin".into());
    }
    app.check_layout("copies",1280.,1800.,1.);
    click(app,"kit_start_invoices_blank");
    assert_eq!(app.space,"invoices_2");
    assert_eq!(app.world.spaces["invoices_2"]["entries"]["value"],json!(["list"]));
    assert_eq!(app.world.spaces["invoices_1"]["entries"]["value"][1][4],1);
    app.check_layout("blank-invoices",1280.,800.,1.);
    for (key,text) in [("client_input","Demo"),("detail_input","0009"),("amount_input","125")] {
        app.press(key.into());
        app.key_pressed(&Key::Character(text.into()),Some(text));
        app.key_pressed(&Key::Named(NamedKey::Enter),None);
    }
    click(app,"add");
    let row=&app.world.spaces["invoices_2"]["entries"]["value"][1];
    assert_eq!(row[2],"0009");
    assert_eq!(row[3].as_f64(),Some(125.));
    app.arrive("origin".into());
}

// The sample is kept intact. The connected app contains expressions and empty
// source slots only. Records are resolved by the same store used by agents.
impl App {
    pub(super) fn ensure_company_app(&mut self,sales:bool)->String{
        let key=if sales{"pipeline"}else{"invoices"};
        let space=format!("company_{key}");
        if !self.world.spaces.contains_key(&space){
            let mut n=SET.iter().find(|s|s.key==key).unwrap().nodes(true);
            n.retain(|id,v| !matches!(id.as_str(),"form"|"add"|"add_label"|"kit_connect"|"message"|"error"|"amount"|"client"|"detail")
                && !matches!(v["in"].as_str(),Some("form"|"client_box"|"detail_box"|"amount_box")));
            let title=if sales{"Company sales"}else{"Company invoices"};
            n.get_mut("title").unwrap()["text"]=json!(title);
            n.get_mut("tip").unwrap()["text"]=json!(Store::COMPANY_TIP);
            n.get_mut("empty").unwrap()["text"]=json!("Open Live work to add your first record.");
            n.insert("kit_work".into(),json!({"kind":"text","in":"page","text":"Open Live work  →","size":16,"color":["blue"],"weight":600,"action":["go","origin"]}));
            n.insert("company_rows".into(),json!({"kind":"state","source":if sales{"records.kit_sales"}else{"records.kit_invoices"},"value":["list"]}));
            n.get_mut("entries").unwrap()["value"]=Store::company_entries(sales);
            if sales{
                n.insert("company_clients".into(),json!({"kind":"state","source":"records.kit_clients","value":["list"]}));
            }
            n.get_mut("status").unwrap()["text"]=Store::company_status(sales);
            n.get_mut("status").unwrap().as_object_mut().unwrap().remove("action");
            let mut ops=vec![json!({"op":"space","space":space})];
            for (key,node) in n{ops.push(json!({"op":"create","space":space,"id":key,"node":node}));}
            ops.extend(medium_store::extra::home_card_ops(&space,title,"personal","Live company records"));
            if let Some(count)=self.world.spaces["origin"]["made"]["value"].as_f64(){
                ops.push(json!({"op":"patch","space":"origin","id":"made","fields":{"value":count+1.}}));
            }
            self.commit(ops);
        }
        space
    }
    pub(super) fn open_company_app(&mut self,sales:bool){
        let space=self.ensure_company_app(sales);
        if self.world.spaces.contains_key(&space){
            self.desk=None;
            self.asking=None;
            if self.space!=space{self.arrive(space);}
        }
    }
}
