use serde_json::{json,Value};

fn id(value:&Value)->Option<u64>{value.get("id")?.as_u64()}
fn folder(value:&Value)->Option<u64>{value.get("folder_id").and_then(Value::as_u64)}
fn parent(value:&Value)->Option<u64>{value.get("parent").and_then(Value::as_u64)}
fn order(value:&Value)->i64{value.get("order").and_then(Value::as_i64).unwrap_or(i64::MAX)}

pub fn import_name(folders:&[Value],game:&str,requested:&str)->String{
    let used:Vec<String>=folders.iter().filter(|folder|folder["game"]==game).filter_map(|folder|folder["name"].as_str().map(str::to_lowercase)).collect();
    let requested=requested.trim();
    if requested.is_empty(){
        let largest=used.iter().filter_map(|name|name.strip_prefix("pob import ")?.parse::<u64>().ok()).max().unwrap_or(0);
        return format!("PoB Import {}",largest.saturating_add(1))
    }
    let base:String=requested.chars().take(80).collect();
    if !used.iter().any(|name|name==&base.to_lowercase()){return base}
    for number in 2..=folders.len()+2{
        let suffix=format!(" {number}");
        let trimmed:String=base.chars().take(80-suffix.len()).collect();
        let candidate=format!("{trimmed}{suffix}");
        if !used.iter().any(|name|name==&candidate.to_lowercase()){return candidate}
    }
    base
}

pub fn reconcile(items:&mut [Value],folders:&mut Vec<Value>){
    let mut next=folders.iter().filter_map(id).max().unwrap_or(0).saturating_add(1);
    for (index,item) in items.iter_mut().enumerate(){
        if item.get("order").is_none(){item["order"]=json!(index as i64)}
        if item.get("folder_id").is_some(){continue}
        let Some(game)=item.get("game").and_then(Value::as_str).filter(|game|matches!(*game,"poe1"|"poe2")) else{continue};
        let category=item.get("category").and_then(Value::as_str).unwrap_or("Manual");
        let found=folders.iter().find(|folder|folder["game"]==game&&folder["legacy_category"]==category).and_then(id);
        let folder_id=if let Some(found)=found{found}else{
            let created=next;next=next.saturating_add(1);
            folders.push(json!({"id":created,"game":game,"name":category,"parent":null,"order":folders.len() as i64,"legacy_category":category}));
            created
        };
        item["folder_id"]=json!(folder_id);
    }
}

pub fn create(folders:&mut Vec<Value>,game:&str,name:&str,parent_id:Option<u64>)->bool{
    let name=name.trim();
    if !matches!(game,"poe1"|"poe2")||name.is_empty()||name.chars().count()>80||folders.len()>=300{return false}
    if parent_id.is_some_and(|id|!folders.iter().any(|folder|folder["id"]==id&&folder["game"]==game)){return false}
    let id=folders.iter().filter_map(id).max().unwrap_or(0).saturating_add(1);
    let order=folders.iter().filter(|folder|folder["game"]==game&&parent(folder)==parent_id).map(order).filter(|order|*order<i64::MAX).max().unwrap_or(-1).saturating_add(1);
    folders.push(json!({"id":id,"game":game,"name":name,"parent":parent_id,"order":order}));
    true
}

pub fn rename(folders:&mut [Value],game:&str,folder_id:u64,name:&str)->bool{
    let name=name.trim();
    if name.is_empty()||name.chars().count()>80{return false}
    let Some(folder)=folders.iter_mut().find(|folder|folder["id"]==folder_id&&folder["game"]==game) else{return false};
    folder["name"]=json!(name);
    true
}

pub fn remove(items:&mut [Value],folders:&mut Vec<Value>,game:&str,folder_id:u64)->bool{
    let Some(index)=folders.iter().position(|folder|folder["id"]==folder_id&&folder["game"]==game) else{return false};
    let destination=parent(&folders[index]);
    for item in items.iter_mut().filter(|item|item["game"]==game&&folder(item)==Some(folder_id)){item["folder_id"]=json!(destination)}
    for child in folders.iter_mut().filter(|child|child["game"]==game&&parent(child)==Some(folder_id)){child["parent"]=json!(destination)}
    folders.remove(index);
    true
}

pub fn remove_with_children(items:&mut Vec<Value>,folders:&mut Vec<Value>,game:&str,folder_id:u64)->bool{
    if !folders.iter().any(|entry|entry["id"]==folder_id&&entry["game"]==game){return false}
    let mut removed=vec![folder_id];
    loop{
        let children:Vec<u64>=folders.iter().filter(|entry|entry["game"]==game&&parent(entry).is_some_and(|id|removed.contains(&id))).filter_map(id).filter(|id|!removed.contains(id)).collect();
        if children.is_empty(){break}
        removed.extend(children);
    }
    items.retain(|item|item["game"]!=game||!folder(item).is_some_and(|id|removed.contains(&id)));
    folders.retain(|entry|entry["game"]!=game||!id(entry).is_some_and(|id|removed.contains(&id)));
    true
}

pub fn move_entry(items:&mut [Value],folders:&mut [Value],game:&str,kind:&str,entry_id:u64,destination:Option<u64>,before:Option<(&str,u64)>)->bool{
    if !matches!(game,"poe1"|"poe2"){return false}
    if destination.is_some_and(|id|!folders.iter().any(|folder|folder["id"]==id&&folder["game"]==game)){return false}
    let is_folder=kind=="folder";
    if !is_folder&&kind!="item"{return false}
    if before==Some((kind,entry_id)){return true}
    if is_folder{
        let Some(source)=folders.iter().find(|folder|folder["id"]==entry_id&&folder["game"]==game) else{return false};
        if destination==Some(entry_id){return false}
        let mut ancestor=destination;
        for _ in 0..folders.len(){
            let Some(current)=ancestor else{break};
            if current==entry_id{return false}
            ancestor=folders.iter().find(|folder|folder["id"]==current).and_then(parent);
        }
        if source["game"]!=game{return false}
    }else if !items.iter().any(|item|item["id"]==entry_id&&item["game"]==game){return false}
    if let Some((before_kind,before_id))=before{
        let exists=match before_kind{
            "folder"=>folders.iter().any(|entry|entry["id"]==before_id&&entry["game"]==game&&parent(entry)==destination),
            "item"=>items.iter().any(|entry|entry["id"]==before_id&&entry["game"]==game&&folder(entry)==destination),
            _=>false,
        };
        if !exists{return false}
    }
    if is_folder{if let Some(entry)=folders.iter_mut().find(|entry|entry["id"]==entry_id){entry["parent"]=json!(destination)}}else if let Some(entry)=items.iter_mut().find(|entry|entry["id"]==entry_id){entry["folder_id"]=json!(destination)}
    let mut siblings:Vec<(bool,u64,i64)>=folders.iter().filter(|entry|entry["game"]==game&&parent(entry)==destination).filter_map(|entry|Some((true,id(entry)?,order(entry))))
        .chain(items.iter().filter(|entry|entry["game"]==game&&folder(entry)==destination).filter_map(|entry|Some((false,id(entry)?,order(entry))))).collect();
    siblings.sort_by_key(|(folder,id,order)|(*order,!*folder,*id));
    siblings.retain(|(folder,id,_)|*folder!=is_folder||*id!=entry_id);
    let position=before.and_then(|(kind,id)|siblings.iter().position(|(folder,entry,_)|*folder==(kind=="folder")&&*entry==id)).unwrap_or(siblings.len());
    siblings.insert(position,(is_folder,entry_id,0));
    for (position,(is_folder,id,_)) in siblings.into_iter().enumerate(){
        if is_folder{if let Some(entry)=folders.iter_mut().find(|entry|entry["id"]==id){entry["order"]=json!(position as i64)}}
        else if let Some(entry)=items.iter_mut().find(|entry|entry["id"]==id){entry["order"]=json!(position as i64)}
    }
    true
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn migrates_flat_categories_and_moves_nested_entries(){
        let mut items=vec![json!({"id":1,"game":"poe1","category":"PoB import","url":"https://example.test"}),json!({"id":2,"game":"poe1","category":"PoB import","url":"https://example.test"})];
        let mut folders=Vec::new();reconcile(&mut items,&mut folders);
        assert_eq!(folders.len(),1);
        let original=id(&folders[0]).unwrap();
        assert_eq!(folder(&items[0]),Some(original));
        assert!(create(&mut folders,"poe1","Subfolder",Some(original)));
        let child=id(&folders[1]).unwrap();
        assert!(move_entry(&mut items,&mut folders,"poe1","item",2,Some(child),None));
        assert_eq!(folder(&items[1]),Some(child));
        assert!(!move_entry(&mut items,&mut folders,"poe1","folder",original,Some(child),None));
        assert!(remove(&mut items,&mut folders,"poe1",child));
        assert_eq!(folder(&items[1]),Some(original));
        let saved_items=serde_json::to_string(&items).unwrap();
        let saved_folders=serde_json::to_string(&folders).unwrap();
        let mut reloaded_items:Vec<Value>=serde_json::from_str(&saved_items).unwrap();
        let mut reloaded_folders:Vec<Value>=serde_json::from_str(&saved_folders).unwrap();
        reconcile(&mut reloaded_items,&mut reloaded_folders);
        assert_eq!(reloaded_folders.len(),1);
        assert_eq!(folder(&reloaded_items[1]),Some(original));
        assert!(move_entry(&mut reloaded_items,&mut reloaded_folders,"poe1","item",2,Some(original),Some(("item",1))));
        assert!(order(&reloaded_items[1])<order(&reloaded_items[0]));
    }
    #[test] fn pob_import_names_follow_existing_folder_names(){
        let folders=vec![json!({"game":"poe1","name":"PoB import 1"}),json!({"game":"poe1","name":"PoB Import 2"}),json!({"game":"poe1","name":"Starter"}),json!({"game":"poe2","name":"PoB Import 9"})];
        assert_eq!(import_name(&folders,"poe1",""),"PoB Import 3");
        assert_eq!(import_name(&folders,"poe1","Starter"),"Starter 2");
        assert_eq!(import_name(&folders,"poe1","My build"),"My build");
        assert_eq!(import_name(&folders,"poe2",""),"PoB Import 10");
    }
    #[test] fn deleting_folder_with_children_keeps_other_games_and_siblings(){
        let mut folders=vec![json!({"id":1,"game":"poe1","parent":null}),json!({"id":2,"game":"poe1","parent":1}),json!({"id":3,"game":"poe1","parent":null}),json!({"id":1,"game":"poe2","parent":null})];
        let mut items=vec![json!({"id":1,"game":"poe1","folder_id":1}),json!({"id":2,"game":"poe1","folder_id":2}),json!({"id":3,"game":"poe1","folder_id":3}),json!({"id":4,"game":"poe2","folder_id":1})];
        assert!(remove_with_children(&mut items,&mut folders,"poe1",1));
        assert_eq!(items.len(),2);assert_eq!(folders.len(),2);
        assert_eq!(items[0]["id"],3);assert_eq!(items[1]["id"],4);
        assert!(!remove_with_children(&mut items,&mut folders,"poe1",1));
    }
}
