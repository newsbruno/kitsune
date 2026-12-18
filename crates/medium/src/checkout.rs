//! Local CLI only. Refuse existing destinations, collisions and partial success.
use super::*;

pub fn checkout(db:&Store,dest:&str)->Result<J,Reject>{
    let snapshot=db.company_snapshot()?;
    snapshot.write_new(std::path::Path::new(dest))?;
    Ok(json!({"directory":dest,"at":snapshot.at,"files":snapshot.files.len()}))
}

/// Read only explicitly selected files. Deleting an exported file never deletes data.
/// This entry point is local-only and unreachable through MCP.
pub fn selected(root:&str,files:&[String])->Result<J,Reject>{
    use medium_kernel::records::invalid;
    if !(1..=512).contains(&files.len()) {
        return Err(invalid("select 1 to 512 records/type/id.json files"));
    }
    let root=PathBuf::from(root);
    if root.is_symlink() || !root.is_dir(){return Err(invalid("expected a checkout directory"))}
    let mut budget=2*1024*1024usize;
    let mut read=|parts:&[&str]|->Result<J,Reject>{
        let mut path=root.clone();
        for part in parts {
            path.push(part);
            if path.is_symlink(){return Err(invalid("checkout entries cannot be symlinks"))}
        }
        if !path.is_file(){return Err(invalid("expected a regular file in the checkout"))}
        let mut bytes=Vec::new();
        std::fs::File::open(path).and_then(|f|f.take(budget as u64+1).read_to_end(&mut bytes))
            .map_err(|e|invalid(e.to_string()))?;
        budget=budget.checked_sub(bytes.len()).ok_or_else(||invalid("selection exceeds 2 MiB"))?;
        serde_json::from_slice(&bytes).map_err(|e|invalid(e.to_string()))
    };
    let mut req=read(&["draft.json"])?;
    if !req["company"].is_string() || req["ops"]!=json!([]) {
        return Err(invalid("use the original checkout draft with an empty ops list"));
    }
    let mut ops=vec![];
    for file in files{
        let parts:Vec<_>=file.split('/').collect();
        let ["records",kind,leaf]=parts.as_slice() else{return Err(invalid("expected records/type/id.json"))};
        let id=leaf.strip_suffix(".json").filter(|id|medium_kernel::is_ident(id)).ok_or_else(||invalid("invalid file name"))?;
        if !medium_kernel::is_ident(kind){return Err(invalid("invalid record type"))}
        let op=read(&parts)?;
        if op["op"]!="put" || op["type"]!=*kind || op["id"]!=id {
            return Err(invalid("record type or ID does not match its file path"));
        }
        ops.push(op);
    }
    req["ops"]=J::Array(ops);
    Ok(req)
}

/// Only compare named files, using the same permissions and simulation as preview.
pub fn diff(db:&Store,root:&str,files:&[String])->Result<J,Reject>{
    let req=selected(root,files)?;
    let preview=db.record_simulate(&req)?;
    let mut changes=vec![];
    for (path,e) in files.iter().zip(preview["effects"].as_array().unwrap()){
        let old=&e["before"];
        let new=&e["after"];
        let keys=old.as_object().into_iter().chain(new.as_object()).flat_map(|m|m.keys())
            .collect::<std::collections::BTreeSet<_>>();
        let fields=keys.into_iter().filter(|k|old.get(*k)!=new.get(*k))
            .map(|k|json!({"field":k,"before":old.get(k),"after":new.get(k)})).collect::<Vec<_>>();
        changes.push(json!({"path":path,"kind":if old.is_null(){"new"}else if fields.is_empty(){"unchanged"}else{"updated"},"fields":fields}));
    }
    Ok(json!({"at":preview["at"],"changes":changes}))
}
