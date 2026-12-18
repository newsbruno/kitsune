//! Keep the cursor readable even when the section is on a hidden tab.
use super::*;
use medium_store::build_feed::Step;

pub(super) fn summary(feed:&[Step],ask:i64)->Option<(String,Option<f64>)>{
    let rows=feed.iter().filter(|s|s.ask==ask);
    if let Some(phase)=rows.clone().find(|s|s.anchor=="phase" && s.status=="active"){
        return Some((phase.detail.clone(),None))
    }
    let mut total=0;
    let mut ready=0;
    let mut fixes=0;
    for s in rows.filter(|s|s.anchor!="phase" && s.status!="split"){
        total+=1;
        ready+=usize::from(s.status=="done");
        fixes+=usize::from(matches!(s.status.as_str(),"retry"|"failed"));
    }
    if total==0{return None}
    let active=feed.iter().find(|s|s.ask==ask && s.status=="active");
    if let Some(step)=active{
        let title=if step.title.is_empty(){"Building"}else{&step.title};
        return Some((format!("{ready}/{total} ready · {title}"),Some(ready as f64/total as f64)))
    }
    let mut text=format!("{ready} of {total} sections ready");
    if fixes>0{text.push_str(&format!(" · {fixes} to fix"))}
    Some((text,Some(ready as f64/total as f64)))
}

pub(super) fn details(feed:&[Step],ask:i64)->Vec<String>{
    let mut rows:Vec<_>=feed.iter().filter(|s|s.ask==ask && s.status!="split"
        && !(s.anchor=="phase" && s.status=="done")).collect();
    rows.sort_by_key(|s|match s.status.as_str(){"active"=>0,"retry"|"failed"=>1,"queued"=>2,_=>3});
    rows.into_iter().take(6).map(|s|{
        let note=match s.status.as_str(){"retry"=>"Repair queued","queued"=>"Queued",_=>&s.detail};
        format!("{} · {} · {note}",nice(&s.author),s.title)
    }).collect()
}

pub(super) fn lines(step:&Step,feed:&[Step])->[String;3]{
    let info=if step.age>=15.{
        format!("Last change {}s ago",step.age as u64)
    }else if step.anchor=="phase"{
        match step.author.as_str(){
            "planner"=>"Next up · Screen previews",
            "critic"=>"Checking the preview",
            "guide"=>"Preparing next steps",
            _=>"Watching for updates",
        }.into()
    }else{
        let count=feed.iter().filter(|s|s.ask==step.ask && matches!(s.status.as_str(),"queued"|"retry")).count();
        match count{
            0=>"Next up · Final checks".into(),
            _=>feed.iter().find(|s|s.ask==step.ask && matches!(s.status.as_str(),"queued"|"retry"))
                .map(|s|format!("Up next · {}",s.title)).unwrap_or_default()
        }
    };
    [step.title.clone(),step.detail.clone(),info]
}

/// Where a builder's card goes: by its cursor, inside the window and above `floor` (the dock's top).
pub(super) fn position(tip:Point,w:f64,floor:f64,d:f64,used:&[Rect])->Rect{
    let width=(228.*d).min((w-16.*d).max(1.));
    let height=87.*d;
    let end=(floor-height).max(8.*d);
    let right=(w-width-8.*d).max(8.*d);
    let x=(if tip.x+width+26.*d>w{tip.x-width-9.*d}else{tip.x+16.*d}).clamp(8.*d,right);
    let y=(tip.y+18.*d).clamp(8.*d,end);
    let at=|a,b|Rect::new(a,b,a+width,b+height);
    let fits=|r:Rect|used.iter().all(|other|r.intersect(*other).area()==0.);
    let preferred=at(x,y);
    if fits(preferred){return preferred}
    for a in [x,right,8.*d]{
        for i in 0..4{
            let b=(8.+94.*i as f64)*d;
            if b<=end && fits(at(a,b)){return at(a,b)}
        }
    }
    preferred
}

#[test]
fn nearby_cursors_keep_separate_balloons(){
    let tip=Point::new(889.,530.);
    let mut used=vec![];
    for _ in 0..4 {
        let r=position(tip,900.,400.,1.,&used);
        assert!(r.x0>=0. && r.x1<=900. && r.y1<=400.);
        assert!(used.iter().all(|u|u.intersect(r).area()==0.));
        used.push(r);
    }
}

#[cfg(test)]
pub(super) fn walkthrough(app:&mut App){
    let mut db=Store::memory(None).unwrap();
    let ask=db.add_ask("origin","Sales").unwrap();
    db.set_ask(ask,"working","test").unwrap();
    for (anchor,author,title,status,detail) in [
        ("r_contacts","ada","Customers","active","Adding labels · 12 shown"),
        ("r_pipeline","milo","Sales pipeline","active","Making the layout fit · try 2"),
        ("r_nav","nova","Navigation","done","Section ready"),
        ("r_projects","iris","Projects","queued","Waiting to start"),
    ]{ db.build_step(ask,&app.space,anchor,author,title,status,detail); }
    app.build_feed=db.build_steps(ask);
    assert_eq!(summary(&app.build_feed,ask).unwrap().0,"1/4 ready · Customers");
    assert!(summary(&app.build_feed,ask+1).is_none());
    app.build_feed[0].age=22.;
    assert_eq!(lines(&app.build_feed[0],&app.build_feed)[2],"Last change 22s ago");
    let old=app.proj.take();
    app.proj=Some(test_projection());
    app.sync_build_cursors();
    assert_eq!(app.cursors.len(),2);
    if let Some(dir)=std::env::var_os("KIT_RENDER_DIR"){
        let (cmds,_)=app.overlays(0.2);
        let tip=app.view()*app.cursors["ada"].at;
        let png=medium_render::cpu::png(&cmds,Rect::new(tip.x-10.,tip.y-10.,tip.x+265.,tip.y+265.),510,[246,246,244,255]);
        std::fs::write(PathBuf::from(dir).join("builder-balloons.png"),png).unwrap();
    }
    app.proj=old;
    app.cursors.clear();
    app.build_feed.clear();
}

// Resolve against the same projection used for painting. Screen visibility,
// parent scroll clips and the camera all affect whether a pointer belongs here.
pub(super) fn visible(p:&Projection,e:usize,viewport:Rect)->Option<Rect>{
    if p.hidden(e) || matches!(p.kind(e),"state"|"link"|"worker"){return None}
    let bounds=|i|p.bounds(i).map(|b|Rect::new(b[0],b[1],b[2],b[3]));
    let mut r=bounds(e)?.intersect(viewport);
    let mut parent=p.scroller(e);
    for _ in 0..64{
        let Some(g)=parent else{break};
        r=r.intersect(bounds(g)?);
        parent=p.scroller(g);
    }
    (r.width()>0. && r.height()>0.).then_some(r)
}

fn belongs(p:&Projection,mut child:usize,root:usize)->bool{
    for _ in 0..64{
        if child==root{return true}
        let Some(parent)=p.parent[child] else{return false};
        child=parent;
    }
    false
}

pub(super) fn target(p:&Projection,anchor:&str,focus:&mut Option<String>,
    viewport:Rect,fresh:&HashMap<String,(Instant,String)>,space:&str,now:Instant)->Option<(Point,Rect)>{
    let root=*p.index.get(anchor)?;
    let region=visible(p,root,viewport)?;
    let locate=|id:&str|{
        let e=*p.index.get(id)?;
        if id.starts_with("ph_") || !belongs(p,e,root){return None}
        let clipped=visible(p,e,region)?;
        Some(clipped.center())
    };
    let current=fresh.iter().filter_map(|(key,(time,_))|{
        let (where_,id)=key.split_once('/')?;
        if where_!=space || *time>now{return None}
        Some((*time,id,locate(id)?))
    }).max_by_key(|v|v.0);
    if let Some((_,id,point))=current{
        if focus.as_deref()!=Some(id){*focus=Some(id.to_owned());}
        return Some((point,region))
    }
    let point=focus.as_deref().and_then(locate).unwrap_or_else(||region.center());
    Some((point,region))
}

impl App{
    pub(super) fn sync_build_cursors(&mut self){
        let Some(p)=&self.proj else{return};
        let (w,h)=self.size();
        let viewport=self.view().inverse().transform_rect_bbox(Rect::new(0.,0.,w,h-self.ribbon()));
        for s in self.build_feed.iter().filter(|s|s.status=="active" && s.space==self.space && s.anchor!="phase"){
            let Some(&root)=p.index.get(&s.anchor) else{continue};
            let Some(region)=visible(p,root,viewport) else{self.cursors.remove(&s.author);continue};
            let at=region.center();
            let presence=Presence{author:s.author.clone(),space:s.space.clone(),intent:String::new(),x:at.x,y:at.y,age_seconds:0.};
            let c=self.cursors.entry(s.author.clone()).or_insert_with(||Cursor::new(presence.clone()));
            let changed=c.presence.space!=s.space || c.section!=s.anchor;
            c.presence=presence;
            if changed{
                c.reset();
                c.section=s.anchor.clone();
                c.focus=None;
            }
            if c.focus.is_none(){
                c.focus=p.ids.iter().enumerate().rev().find(|(e,id)|*e!=root && !id.starts_with("ph_")
                    && belongs(p,*e,root) && visible(p,*e,region).is_some()).map(|(_,id)|id.clone());
            }
        }
    }
}

#[cfg(test)]
fn test_projection()->Projection{
    let nodes=json!({
        "r_contacts":{"kind":"group","layout":"column","x":10,"y":35,"w":200,"h":100,"scroll":true},
        "r_pipeline":{"kind":"group","layout":"column","x":10,"y":160,"w":200,"h":100},
        "r_hidden":{"kind":"group","layout":"column","x":10,"y":160,"w":200,"h":100,"show":false},
        "other":{"kind":"text","in":"r_pipeline","text":"Open deals","size":14},
        "row":{"kind":"text","in":"r_contacts","text":"Alex","size":14}
    });
    medium_kernel::project(nodes.as_object().unwrap(),&Default::default(),0.).unwrap()
}

#[test]
fn tracks_only_visible_work_in_the_current_region(){
    let mut p=test_projection();
    let viewport=Rect::new(0.,0.,900.,500.);
    let now=Instant::now();
    let arrivals=HashMap::from([("demo/row".into(),(now,"ada".into())),("demo/other".into(),(now,"ada".into()))]);
    let mut focus=None;
    let get=|p:&Projection,id:&str,f:&mut Option<String>,v|target(p,id,f,v,&arrivals,"demo",now);
    let (point,_)=get(&p,"r_contacts",&mut focus,viewport).unwrap();
    assert_eq!(focus.as_deref(),Some("row"));
    assert_eq!(point,visible(&p,p.index["row"],viewport).unwrap().center());
    assert!(get(&p,"r_hidden",&mut focus,viewport).is_none());
    assert!(get(&p,"r_contacts",&mut focus,Rect::new(400.,0.,800.,400.)).is_none());
    p.offsets.insert(p.index["r_contacts"],90.);
    assert!(visible(&p,p.index["row"],viewport).is_none());
    let (point,region)=get(&p,"r_contacts",&mut focus,viewport).unwrap();
    assert_eq!(point,region.center());
}
