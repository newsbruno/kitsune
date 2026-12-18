//! Local prototype sign-in. World actions only see a disposable comparison marker.
//! This UI is not an authorization boundary for access to a Kitsune database.
use super::*;
use ring::{pbkdf2,rand::{SecureRandom,SystemRandom}};
use std::num::NonZeroU32;

const PREFIX:&str="kitsune:pbkdf2-v1:";
const COST:NonZeroU32=NonZeroU32::new(600_000).unwrap();

fn verifier(input:&str)->Result<String,&'static str>{
    let mut data=[0u8;48];
    let (salt,key)=data.split_at_mut(16);
    SystemRandom::new().fill(salt).map_err(|_|"Could not prepare a local account.")?;
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256,COST,salt,input.as_bytes(),key);
    Ok(format!("{PREFIX}{}",data.iter().map(|b|format!("{b:02x}")).collect::<String>()))
}

fn matches_password(stored:&str,input:&str)->bool{
    if input.is_empty(){return false}
    let Some(hex)=stored.strip_prefix(PREFIX) else{return stored==input};
    if hex.len()!=96 || !hex.is_ascii(){return false}
    let mut bytes=[0u8;48];
    for (i,b) in bytes.iter_mut().enumerate(){
        let Ok(x)=u8::from_str_radix(&hex[2*i..2*i+2],16) else{return false};
        *b=x;
    }
    pbkdf2::verify(pbkdf2::PBKDF2_HMAC_SHA256,COST,&bytes[..16],input.as_bytes(),&bytes[16..]).is_ok()
}

pub(super) fn mask(text:&str)->String {"•".repeat(text.chars().count())}

pub(super) fn edit(buf:&mut String,caret:&mut usize,all:&mut bool,key:&Key,text:Option<&str>,mods:ModifiersState){
    let cmd=mods.super_key()||mods.control_key();
    if cmd && matches!(key,Key::Character(c) if matches!(c.as_str(),"c"|"x")) {return}
    if cmd && matches!(key,Key::Character(c) if c=="v"){
        let pasted=clip_get();
        paste(buf,caret,all,&pasted);
        return
    }
    edit_keys(buf,caret,all,key,text,cmd,mods.alt_key(),false,false);
}

fn paste(buf:&mut String,caret:&mut usize,all:&mut bool,text:&str){
    let line=text.trim_end_matches(['\r','\n']);
    if line.chars().any(char::is_control) || line.is_empty(){return}
    edit_keys(buf,caret,all,&Key::Character("v".into()),Some(line),false,false,false,false);
}

impl App {
    pub(super) fn private_edit(&self)->bool{
        self.editing.as_ref().is_some_and(|(id,_,_)| self.private_input.as_deref()==Some(id))
    }

    // The earlier generated login draws a second line of dots over invisible
    // editable text. Replace both with one native masked run, including on blur.
    pub(super) fn hide_password(&self,nodes:&mut serde_json::Map<String,J>){
        let Some((id,target,text))=self.password_draft.as_ref().or_else(||self.editing.as_ref().filter(|_|self.private_edit())) else{return};
        let Some(node)=nodes.get_mut(id) else{return};
        node["text"]=json!(mask(text));
        node["color"]=json!(["ink"]);
        node["lines"]=json!(1);
        if let Some(state)=nodes.get_mut(target){state["value"]=json!("");}
        if target=="auth_pass" {
            if let Some(dots)=nodes.get_mut("auth_dots"){dots["text"]=json!("");}
        }
    }

    pub(super) fn submit_login(&mut self){
        let input=self.password_draft.take().map(|v|v.2).unwrap_or_default();
        match self.login_changes(&input){
            Ok(ops) if !ops.is_empty()=>self.commit(ops),
            Ok(_)=>{},
            Err(e)=>self.say(e),
        }
        self.rebuild(false);
    }

    fn login_changes(&self,input:&str)->Result<Vec<J>,&'static str>{
        const BAD:&str="This login form needs a compatible local sign-in action. No password was saved.";
        let space=&self.space;
        let nodes=self.world.space(space).map_err(|_|BAD)?;
        let field=|name:&str|nodes.get(name).and_then(|n|n["value"].as_str()).ok_or(BAD);
        let signup=field("auth_mode")?=="signup";
        let email=field("auth_email")?.trim().to_lowercase();
        let mut trial=self.world.clone();
        let app=&mut trial.spaces[space];
        let rows=app["auth_users"]["value"].as_array_mut().ok_or(BAD)?;
        if rows.first()!=Some(&json!("list")){return Err(BAD)}
        let n=rows.len();
        let mut matched=false;
        for row in &mut rows[1..] {
            if row[0]!="list" || !row[4].is_string(){return Err(BAD)}
            let yes=!signup && !matched && row[3]==email && matches_password(row[4].as_str().unwrap(),input);
            matched|=yes;
            row[4]=json!(if yes{"accepted"}else{"unmatched"});
        }
        app["auth_pass"]["value"]=json!(if signup {"x".repeat(input.chars().count().min(1024))}else{"accepted".to_owned()});
        let op=json!({"op":"activate","space":space,"id":"auth_btn"});
        let (after,_)=medium_kernel::apply_batch(&trial,&[op]).map_err(|_|BAD)?;
        let result=after.space(space).map_err(|_|BAD)?;
        let patch=|id:&str,value:J|json!({"op":"patch","space":space,"id":id,"fields":{"value":value}});
        let mut ops=vec![];
        let session=result.get("auth_session").and_then(|s|s["value"].as_str()).ok_or(BAD)?;
        let success=!session.is_empty() && session!=field("auth_session")?;
        if success && !signup && !matched{return Err(BAD)}
        if signup && success {
            let generated=result["auth_users"]["value"].as_array().ok_or(BAD)?;
            if generated.len()!=n+1 || generated[n][1]!=session || input.chars().count()<8 {return Err(BAD)}
            let mut row=generated[n].clone();
            if row.as_array().is_none_or(|r|r.len()!=5) || row[0]!="list" {return Err(BAD)}
            row[4]=json!(verifier(input)?);
            let mut users=nodes["auth_users"]["value"].clone();
            users.as_array_mut().ok_or(BAD)?.push(row);
            ops.push(patch("auth_users",users));
        }
        for name in ["auth_session","auth_error","auth_email","auth_name","auth_pass"]{
            let prev=field(name)?;
            let next=if name=="auth_pass"{""}else{result.get(name).and_then(|n|n["value"].as_str()).ok_or(BAD)?};
            if prev!=next {ops.push(patch(name,json!(next)));}
        }
        Ok(ops)
    }
}

#[test]
fn masked_editing_preserves_spaces_unicode_and_selection(){
    let (mut s,mut pos,mut all)=(String::new(),0,false);
    paste(&mut s,&mut pos,&mut all," 0é42 \r\n");
    assert_eq!(s," 0é42 ");
    assert_eq!(mask(&s),"••••••");
    edit(&mut s,&mut pos,&mut all,&Key::Named(NamedKey::ArrowLeft),None,ModifiersState::empty());
    edit(&mut s,&mut pos,&mut all,&Key::Named(NamedKey::Backspace),None,ModifiersState::empty());
    assert_eq!(s," 0é4 ");
    all=true;
    edit(&mut s,&mut pos,&mut all,&Key::Character("x".into()),None,ModifiersState::SUPER);
    assert!(all);
    paste(&mut s,&mut pos,&mut all,"00004200");
    assert_eq!(s,"00004200");
}

#[cfg(test)]
pub(super) fn walkthrough(app:&mut App){
    let nodes:J=if let Some(path)=std::env::var_os("KIT_LOGIN_FIXTURE"){
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }else{
        let signup=json!(["eq",["@","auth_mode","value"],"signup"]);
        let accepted=json!(["or",signup,["eq",["get",["get",["@","auth_users","value"],0],3],["@","auth_pass","value"]]]);
        json!({
            "auth_users":{"kind":"state","value":["list"]},
            "auth_session":{"kind":"state","value":""},
            "auth_error":{"kind":"state","value":""},
            "auth_email":{"kind":"state","value":"tester@example.invalid"},
            "auth_name":{"kind":"state","value":"Demo"},
            "auth_pass":{"kind":"state","value":""},
            "auth_mode":{"kind":"state","value":"signup"},
            "auth_passt":{"kind":"text","edit":"auth_pass","text":["@","auth_pass","value"],"label":"password"},
            "auth_btn":{"kind":"text","text":"Submit","keys":"enter","action":["do",
                ["set","auth_users",["if",signup,["list",["list","u1","Demo",["@","auth_email","value"],["@","auth_pass","value"]]],["@","auth_users","value"]]],
                ["set","auth_session",["if",accepted,"u1",""]],
                ["set","auth_error",["if",accepted,"","Try again"]]]}
        })
    };
    let mut ops=vec![json!({"op":"space","space":"demo_login"})];
    for (id,node) in nodes.as_object().unwrap(){ops.push(json!({"op":"create","space":"demo_login","id":id,"node":node}));}
    app.commit(ops);
    app.arrive("demo_login".into());
    let secret=" 00003142é ";
    let type_value=|a:&mut App,s:&str|{
        a.press("auth_passt".into());
        a.key_pressed(&Key::Character(s.into()),Some(s));
        assert_eq!(a.proj.as_ref().unwrap().get("auth_passt","text").unwrap().text(),mask(s));
        assert_eq!(a.proj.as_ref().unwrap().get("auth_pass","value").unwrap().text(),"");
    };
    type_value(app,secret);
    app.key_pressed(&Key::Named(NamedKey::Enter),None);
    assert_eq!(app.world.spaces["demo_login"]["auth_session"]["value"],"u1");
    assert!(!app.store.read().unwrap().1.to_json().to_string().contains(secret));
    let reset=|a:&mut App|{
        a.commit([("auth_session",""),("auth_email","tester@example.invalid"),("auth_mode","login")].map(|(id,v)|
            json!({"op":"patch","space":"demo_login","id":id,"fields":{"value":v}})).to_vec());
    };
    reset(app);
    type_value(app,"wrong code");
    app.leave_edit();
    app.press("auth_btn".into());
    assert_eq!(app.world.spaces["demo_login"]["auth_session"]["value"],"");
    assert_ne!(app.world.spaces["demo_login"]["auth_error"]["value"],"");
    type_value(app,secret);
    app.key_pressed(&Key::Named(NamedKey::Tab),None);
    app.leave_edit();
    app.press("auth_btn".into());
    assert_eq!(app.world.spaces["demo_login"]["auth_session"]["value"],"u1");
    app.arrive("origin".into());
}
