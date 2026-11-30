use std::{collections::HashMap,io::{Read,Write},time::Duration};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
use flate2::{read::{GzDecoder,ZlibDecoder},write::GzEncoder,Compression};
use serde_json::{json,Value};

const MAX_IMPORT:usize=2_000_000;
const MAX_XML:usize=8_000_000;

fn pobb_url(input:&str)->Option<String>{
    let url=reqwest::Url::parse(input).ok()?;
    if url.scheme()!="https" || url.host_str()!=Some("pobb.in") || url.port().is_some() || url.query().is_some() || url.fragment().is_some(){return None}
    let parts:Vec<_>=url.path_segments()?.filter(|part|!part.is_empty()).collect();
    if parts.is_empty() || parts.len()>3 || parts.iter().any(|part|part.len()>80 || !part.bytes().all(|byte|byte.is_ascii_alphanumeric()||byte==b'-'||byte==b'_')){return None}
    Some(format!("https://pobb.in/{}/raw",parts.join("/")))
}
fn resolve_input(input:&str)->Result<String,String>{
    let Some(url)=pobb_url(input.trim()) else{return Ok(input.into())};
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e|e.to_string())?;
    let response=client.get(url).send().and_then(|response|response.error_for_status()).map_err(|_|"Could not download this pobb.in build".to_string())?;
    let mut body=Vec::new();
    response.take((MAX_IMPORT+1) as u64).read_to_end(&mut body).map_err(|_|"Could not read this pobb.in build".to_string())?;
    if body.len()>MAX_IMPORT{return Err("PoB import is too large".into())}
    String::from_utf8(body).map_err(|_|"PoB export is not UTF-8".into())
}
fn decode_build(input:&str)->Result<String,String>{
    let input=input.trim();
    if input.len()>MAX_IMPORT{return Err("PoB import is too large".into())}
    if input.starts_with('<'){return Ok(input.into())}
    let bytes=URL_SAFE_NO_PAD.decode(input.trim_end_matches('=')).map_err(|_|"Paste a PoB export code or XML file".to_string())?;
    let decoder=ZlibDecoder::new(bytes.as_slice());
    let mut xml=Vec::new();
    decoder.take((MAX_XML+1) as u64).read_to_end(&mut xml).map_err(|_|"Could not decompress the PoB code".to_string())?;
    if xml.len()>MAX_XML{return Err("PoB XML is too large".into())}
    String::from_utf8(xml).map_err(|_|"PoB XML is not UTF-8".into())
}
fn item_details(raw:&str)->Option<(String,String,String,Vec<String>)>{
    let lines:Vec<_>=raw.lines().map(str::trim).filter(|line|!line.is_empty()).collect();
    let rarity=lines.first()?.strip_prefix("Rarity: ")?.trim();
    let name=lines.get(1)?.to_string();
    let base=if matches!(rarity,"RARE"|"UNIQUE"|"RELIC") {lines.get(2)?.to_string()}else{name.clone()};
    let title=if rarity=="UNIQUE" || rarity=="RELIC" {name.clone()}else{base.clone()};
    let mods=clean_mods(lines.iter().skip(if base==name{2}else{3}).copied());
    Some((rarity.into(),title,base,mods))
}
fn clean_mods<'a>(lines:impl IntoIterator<Item=&'a str>)->Vec<String>{
    let mut result:Vec<String>=Vec::new();
    for line in lines {
        let line=line.trim();
        if line.is_empty() || ["Unique ID:","LevelReq:","Item Level:","Quality:","Sockets:","Level:","Implicits:","Requires ","Corrupted","Mirrored","Variant:","--------"].iter().any(|prefix|line.starts_with(prefix)){continue}
        if line.chars().next().is_some_and(char::is_lowercase) && !result.is_empty(){result.last_mut().unwrap().push(' ');result.last_mut().unwrap().push_str(line);}
        else if result.len()<30{result.push(line.to_string());}
    }
    result
}
fn item_mod_groups(raw:&str)->Vec<String>{
    let mut groups=Vec::new();let mut implicits=0usize;
    let lines:Vec<_>=raw.lines().map(str::trim).filter(|line|!line.is_empty()).collect();
    let skip=if lines.first().is_some_and(|line|line.starts_with("Rarity: ")){if lines.get(1)==lines.get(2){2}else{3}}else{0};
    for line in lines.into_iter().skip(skip){
        if let Some(count)=line.strip_prefix("Implicits:"){implicits=count.trim().parse().unwrap_or(0);continue}
        if line.is_empty() || ["Unique ID:","LevelReq:","Item Level:","Quality:","Sockets:","Level:","Requires ","Corrupted","Mirrored","Variant:","--------"].iter().any(|prefix|line.starts_with(prefix)){continue}
        if line.chars().next().is_some_and(char::is_lowercase)&&!groups.is_empty(){continue}
        let group=if line.starts_with("{crafted}"){"crafted"}else if line.starts_with("{fractured}"){"fractured"}else if implicits>0{"implicit"}else{"explicit"};
        groups.push(group.into());if implicits>0{implicits-=1}
        if groups.len()>=30{break}
    }
    groups
}
pub fn normalize_item_mods(item:&mut Value){
    let Some(old)=item.get("mods").and_then(Value::as_array) else{return};
    let old:Vec<String>=old.iter().filter_map(Value::as_str).map(str::to_string).collect();
    let cleaned=clean_mods(old.iter().map(String::as_str));
    if old!=cleaned {item["mods"]=json!(cleaned);item["mod_groups"]=json!([]);item["selected_mods"]=json!([]);item["reviewed"]=json!(false);}
}
fn trade_stats(game:&str)->Vec<(String,String)>{
    let endpoint=if game=="poe2"{"https://www.pathofexile.com/api/trade2/data/stats"}else{"https://www.pathofexile.com/api/trade/data/stats"};
    let Ok(client)=reqwest::blocking::Client::builder().user_agent("Prospero/1.0 (Path of Exile trade search)").timeout(Duration::from_secs(15)).build() else{return Vec::new()};
    let Ok(response)=client.get(endpoint).send().and_then(|response|response.error_for_status()) else{return Vec::new()};
    let Ok(data)=response.json::<Value>() else{return Vec::new()};
    data.get("result").and_then(Value::as_array).into_iter().flatten().filter(|group|matches!(group.get("label").and_then(Value::as_str),Some("Explicit"|"Implicit"|"Pseudo"|"Crafted"|"Fractured")))
        .flat_map(|group|group.get("entries").and_then(Value::as_array).into_iter().flatten())
        .filter_map(|entry|Some((entry.get("text")?.as_str()?.to_string(),entry.get("id")?.as_str()?.to_string()))).collect()
}
pub fn current_league(game:&str)->Result<String,String>{
    let endpoint=if game=="poe2"{"https://www.pathofexile.com/api/trade2/data/leagues"}else{"https://www.pathofexile.com/api/trade/data/leagues"};
    reqwest::blocking::Client::builder().user_agent("Prospero/1.0 (Path of Exile trade search)").timeout(Duration::from_secs(15)).build().ok()
        .and_then(|client|client.get(endpoint).send().ok()?.error_for_status().ok()?.json::<Value>().ok())
        .and_then(|data|data["result"].as_array()?.iter().filter_map(|entry|entry["id"].as_str()).find(|id|!id.contains("Hardcore")&&!id.contains("Ruthless")&&*id!="Standard").map(str::to_string))
        .ok_or_else(||"Could not determine the current trade league. Enter a league manually or try again.".into())
}
pub fn with_league(url:&str,league:&str)->Option<String>{
    if league.is_empty()||league.len()>80||league.contains('/')||league.contains('\\'){return None}
    let mut url=reqwest::Url::parse(url).ok()?;
    if url.scheme()!="https"||url.host_str()!=Some("www.pathofexile.com"){return None}
    let parts:Vec<String>=url.path_segments()?.map(str::to_string).collect();
    if !matches!(parts.as_slice(),[a,b,_,_] if a=="trade"&&b=="search")&&!matches!(parts.as_slice(),[a,b,c,_,_] if a=="trade2"&&b=="search"&&c=="poe2"){return None}
    let mut changed=parts;let index=changed.len()-2;changed[index]=league.into();
    url.path_segments_mut().ok()?.clear().extend(changed.iter().map(String::as_str));
    Some(url.to_string())
}
fn stat_pattern(line:&str)->Option<(String,f64)>{
    let mut line=line.trim();
    while line.starts_with('{') {let end=line.find('}')?;line=line[end+1..].trim_start();}
    let line=line.split('{').next()?.trim();
    let mut pattern=String::new();let mut first=None;let bytes=line.as_bytes();let mut index=0;
    while index<bytes.len(){
        if bytes[index].is_ascii_digit(){
            let start=index;while index<bytes.len()&&(bytes[index].is_ascii_digit()||bytes[index]==b'.'){index+=1}
            if first.is_none(){first=line[start..index].parse::<f64>().ok();}
            pattern.push('#');
        }else{
            let ch=line[index..].chars().next()?;pattern.push(ch);index+=ch.len_utf8();
        }
    }
    let value=first.unwrap_or(0.0);
    if value>100_000.0{return None}
    let mut normalized:String=pattern.chars().filter(|c|!c.is_whitespace()).flat_map(char::to_lowercase).collect();
    if normalized=="#%reducedchargesperuse" {normalized="#%reducedflaskchargesused".into();}
    Some((normalized,(value*0.8*10.0).floor()/10.0))
}
fn matching_stats(line:&str,stats:&[(String,String)])->Vec<(String,f64)>{
    let Some((pattern,min))=stat_pattern(line) else{return Vec::new()};
    stats.iter().filter(|(text,_)|text.chars().filter(|c|!c.is_whitespace()).flat_map(char::to_lowercase).collect::<String>()==pattern).map(|(_,id)|(id.clone(),min)).collect()
}
fn match_stat(line:&str,stats:&[(String,String)])->Option<(String,f64)>{
    matching_stats(line,stats).into_iter().next()
}
fn search_url(game:&str,league:&str,rarity:&str,name:&str,base:&str,mods:&[String],stats:&[(String,String)])->Result<(String,usize),String>{
    let mut filters=Vec::new();
    for line in mods {if let Some((id,min))=match_stat(line,stats){if !filters.iter().any(|v:&Value|v["id"]==id){filters.push(if min>0.0{json!({"id":id,"value":{"min":min}})}else{json!({"id":id})});}if filters.len()==4{break}}}
    let matched_mods=filters.len();
    let url=search_url_from_filters(game,league,rarity,name,base,&filters)?;
    Ok((url,matched_mods))
}
fn search_url_from_filters(game:&str,league:&str,rarity:&str,name:&str,base:&str,filters:&[Value])->Result<String,String>{
    let mut query=json!({"status":{"option":"securable"},"stats":[{"type":"and","filters":filters}]});
    if rarity=="UNIQUE" || rarity=="RELIC" {query["name"]=json!(name);}
    if !base.is_empty(){query["type"]=json!(base);}
    let mut encoder=GzEncoder::new(Vec::new(),Compression::default());
    encoder.write_all(query.to_string().as_bytes()).map_err(|e|e.to_string())?;
    let code=URL_SAFE_NO_PAD.encode(encoder.finish().map_err(|e|e.to_string())?);
    let league=league.trim();
    let league=if league.is_empty(){"Standard"}else{league};
    let prefix=if game=="poe2"{"https://www.pathofexile.com/trade2/search/poe2"}else{"https://www.pathofexile.com/trade/search"};
    let mut url=reqwest::Url::parse(prefix).map_err(|e|e.to_string())?;
    url.path_segments_mut().map_err(|_|"Invalid trade URL")?.push(league).push(&code);
    Ok(url.to_string())
}
pub struct ModifierSelectionError { pub message:String, pub unmatched:Vec<usize> }
fn selected_filters(item:&Value,selected:&[usize],stats:&[(String,String)])->(Vec<Value>,Vec<usize>){
    let mut seen=std::collections::HashSet::new();let mut filters=Vec::new();let mut unmatched=Vec::new();
    for index in selected {
        let Some(line)=item["mods"].get(*index).and_then(Value::as_str) else{unmatched.push(*index);continue};
        let candidates=matching_stats(line,stats);
        let pattern=stat_pattern(line).map(|(pattern,_)|pattern);
        let duplicated=pattern.as_ref().is_some_and(|pattern|selected.iter().filter(|other|item["mods"].get(**other).and_then(Value::as_str).and_then(stat_pattern).is_some_and(|(other,_)|other==*pattern)).count()>1);
        let preferred=item["mod_groups"].get(*index).and_then(Value::as_str).unwrap_or(if duplicated{"implicit"}else{"explicit"});
        let chosen=candidates.iter().find(|(id,_)|id.starts_with(&format!("{preferred}."))&&!seen.contains(id)).or_else(||candidates.iter().find(|(id,_)|!seen.contains(id)));
        if let Some((id,min))=chosen.filter(|_|filters.len()<4){seen.insert(id.clone());filters.push(if *min>0.0{json!({"id":id,"value":{"min":min}})}else{json!({"id":id})});}
        else{unmatched.push(*index)}
    }
    (filters,unmatched)
}
pub fn selected_url(item:&Value,selected:&[usize])->Result<(String,usize),ModifierSelectionError>{
    let error=|message:&str|ModifierSelectionError{message:message.into(),unmatched:Vec::new()};
    let game=item["game"].as_str().ok_or_else(||error("Missing game"))?;
    let base=item["base"].as_str().ok_or_else(||error("Missing base"))?;
    let title=item["title"].as_str().ok_or_else(||error("Missing title"))?;
    let league=item["league"].as_str().unwrap_or("Standard");
    let rarity=if title!=base{"UNIQUE"}else{"RARE"};
    let stats=trade_stats(game);
    if !selected.is_empty() && stats.is_empty(){return Err(error("Could not load trade modifiers. Try again in a moment."))}
    let (filters,unmatched)=selected_filters(item,selected,&stats);
    if !unmatched.is_empty(){return Err(ModifierSelectionError{message:format!("Only {} of {} selected modifiers match trade filters. Choose supported modifiers.",selected.len()-unmatched.len(),selected.len()),unmatched})}
    let url=search_url_from_filters(game,league,rarity,title,base,&filters).map_err(|message|error(&message))?;
    Ok((url,filters.len()))
}
pub fn buyout_url(input:&str)->Option<String>{
    let mut url=reqwest::Url::parse(input).ok()?;
    if url.scheme()!="https"||url.host_str()!=Some("www.pathofexile.com"){return None}
    let segments:Vec<_>=url.path_segments()?.collect();
    if !matches!(segments.as_slice(),["trade","search",_,_]|["trade2","search","poe2",_,_]){return None}
    let code=segments.last()?;
    let bytes=URL_SAFE_NO_PAD.decode(code.trim_end_matches('=')).ok()?;
    let mut decoder=GzDecoder::new(bytes.as_slice());
    let mut data=Vec::new();
    decoder.take(100_001).read_to_end(&mut data).ok()?;
    if data.len()>100_000{return None}
    let mut query:Value=serde_json::from_slice(&data).ok()?;
    if query.get("status").and_then(|status|status.get("option")).and_then(Value::as_str)==Some("securable"){return Some(input.into())}
    query["status"]=json!({"option":"securable"});
    let mut encoder=GzEncoder::new(Vec::new(),Compression::default());
    encoder.write_all(query.to_string().as_bytes()).ok()?;
    let code=URL_SAFE_NO_PAD.encode(encoder.finish().ok()?);
    url.path_segments_mut().ok()?.pop().push(&code);
    Some(url.to_string())
}
pub fn import(input:&str,league:&str)->Result<(String,Vec<Value>),String>{
    let input=resolve_input(input)?;
    let xml=decode_build(&input)?;
    let doc=roxmltree::Document::parse(&xml).map_err(|_|"Could not parse PoB XML".to_string())?;
    let game=match doc.root_element().tag_name().name(){"PathOfBuilding"=>"poe1","PathOfBuilding2"=>"poe2",_=>return Err("This is not a PoB or PoB2 build".into())};
    let league=if league.trim().is_empty(){current_league(game)?}else{league.trim().to_string()};
    let items=doc.descendants().find(|node|node.has_tag_name("Items")).ok_or("The build has no Items section")?;
    let mut by_id=HashMap::new();
    for item in items.children().filter(|node|node.has_tag_name("Item")) {if let (Some(id),Some(raw))=(item.attribute("id"),item.text()){by_id.insert(id,raw);}}
    let active=items.attribute("activeItemSet");
    let set=items.children().filter(|node|node.has_tag_name("ItemSet")).find(|node|node.attribute("id")==active).or_else(||items.children().find(|node|node.has_tag_name("ItemSet"))).ok_or("The build has no item set")?;
    let stats=trade_stats(game);
    let mut result=Vec::new();
    for slot in set.children().filter(|node|node.has_tag_name("Slot")) {
        let Some(raw)=slot.attribute("itemId").and_then(|id|by_id.get(id)) else{continue};
        let Some((rarity,title,base,mods))=item_details(raw) else{continue};
        let slot_name=slot.attribute("name").unwrap_or("Item");
        let name=if matches!(rarity.as_str(),"UNIQUE"|"RELIC"){title.as_str()}else{""};
        let (url,matched_mods)=search_url(game,&league,&rarity,name,&base,&mods,&stats)?;
        let mod_groups=item_mod_groups(raw);
        result.push(json!({"game":game,"slot":slot_name,"title":title,"base":base,"mods":mods,"mod_groups":mod_groups,"matched_mods":matched_mods,"league":league,"url":url,"acquired":false,"reviewed":false,"selected_mods":[]}));
        if result.len()>=100{break}
    }
    if result.is_empty(){return Err("The active PoB item set has no equipped items".into())}
    Ok((game.into(),result))
}

pub fn regenerate(items:&mut [Value])->usize{
    let poe1=trade_stats("poe1");let poe2=trade_stats("poe2");
    let mut updated=0;
    for item in items {
        if item.get("slot").and_then(Value::as_str)==Some("Manual") || item.get("custom_link").and_then(Value::as_bool)==Some(true){continue}
        let Some(game)=item.get("game").and_then(Value::as_str) else{continue};
        let Some(base)=item.get("base").and_then(Value::as_str) else{continue};
        let Some(title)=item.get("title").and_then(Value::as_str) else{continue};
        let league=item.get("league").and_then(Value::as_str).map(str::to_string).or_else(||item.get("url").and_then(Value::as_str).and_then(|url|reqwest::Url::parse(url).ok()).and_then(|url|url.path_segments().and_then(|parts|parts.rev().nth(1).map(str::to_string)))).unwrap_or_else(||"Standard".into());
        let selected:Vec<usize>=item.get("selected_mods").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).filter_map(|index|usize::try_from(index).ok()).collect();
        let rarity=if title!=base{"UNIQUE"}else{"RARE"};
        let stats=if game=="poe2"{&poe2}else{&poe1};
        let (filters,unmatched)=selected_filters(item,&selected,stats);
        if unmatched.is_empty(){if let Ok(url)=search_url_from_filters(game,&league,rarity,title,base,&filters){item["url"]=json!(url);item["matched_mods"]=json!(filters.len());item["league"]=json!(league);updated+=1;}}
    }
    updated
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn parses_active_item_set(){
        let xml=r#"<PathOfBuilding><Items activeItemSet="2"><Item id="1">Rarity: UNIQUE&#10;Headhunter&#10;Leather Belt</Item><Item id="2">Rarity: RARE&#10;Doom Band&#10;Two-Stone Ring&#10;+35% to Fire Resistance</Item><ItemSet id="1"><Slot name="Belt" itemId="1"/></ItemSet><ItemSet id="2"><Slot name="Ring 1" itemId="2"/></ItemSet></Items></PathOfBuilding>"#;
        let (game,items)=import(xml,"Standard").unwrap();assert_eq!(game,"poe1");assert_eq!(items.len(),1);assert_eq!(items[0]["slot"],"Ring 1");assert_eq!(items[0]["base"],"Two-Stone Ring");
        let code=items[0]["url"].as_str().unwrap().rsplit('/').next().unwrap();let bytes=URL_SAFE_NO_PAD.decode(code).unwrap();let mut decoder=flate2::read::GzDecoder::new(bytes.as_slice());let mut query=String::new();decoder.read_to_string(&mut query).unwrap();assert!(query.contains("Two-Stone Ring"));
    }
    #[test] fn decodes_pob_export_code(){
        let xml="<PathOfBuilding2><Items/></PathOfBuilding2>";
        let mut encoder=flate2::write::ZlibEncoder::new(Vec::new(),Compression::default());
        encoder.write_all(xml.as_bytes()).unwrap();
        let code=URL_SAFE_NO_PAD.encode(encoder.finish().unwrap());
        assert_eq!(decode_build(&code).unwrap(),xml);
    }
    #[test] fn pobb_links_are_limited_to_pobb_in(){assert_eq!(pobb_url("https://pobb.in/abc"),Some("https://pobb.in/abc/raw".into()));assert!(pobb_url("https://evil.example/abc").is_none());}
    #[test] fn matches_numeric_mod(){let stats=vec![("+#% to Fire Resistance".into(),"explicit.stat_1".into()),("+# to Strength".into(),"explicit.stat_2".into()),("+# to maximum Life".into(),"explicit.stat_3".into())];assert_eq!(match_stat("+35% to Fire Resistance",&stats),Some(("explicit.stat_1".into(),28.0)));assert_eq!(match_stat("+54 to Strength",&stats),Some(("explicit.stat_2".into(),43.2)));assert_eq!(match_stat("{fractured}+155 to maximum Life",&stats),Some(("explicit.stat_3".into(),124.0)));}
    #[test] fn parses_wrapped_mods_and_multiple_values(){
        let raw="Rarity: UNIQUE\nThe Covetous Dark\nEye Gouger\nUnique ID: abc\nLevelReq: 64\nSkills fire an additional Projectile\nGain a random Shrine Buff for 15 seconds when you Blind a\nnon-Blinded Rare or Unique Enemy";
        let (_,_,_,mods)=item_details(raw).unwrap();
        assert_eq!(mods,["Skills fire an additional Projectile","Gain a random Shrine Buff for 15 seconds when you Blind a non-Blinded Rare or Unique Enemy"]);
        let stats=vec![("Skills fire an additional Projectile".into(),"explicit.stat_1".into()),("Adds # to # Physical Damage".into(),"explicit.stat_2".into())];
        assert_eq!(match_stat(&mods[0],&stats),Some(("explicit.stat_1".into(),0.0)));
        assert_eq!(match_stat("Adds 43 to 61 Physical Damage",&stats),Some(("explicit.stat_2".into(),34.4)));
        let percent=vec![("#% increased Area of Effect".into(),"explicit.stat_3".into()),("Grants #% increased Area of Effect per #% Quality".into(),"explicit.stat_4".into())];
        assert_eq!(match_stat("15% increased Area of Effect",&percent),Some(("explicit.stat_3".into(),12.0)));
        assert_eq!(match_stat("Grants 1% increased Area of Effect per 4% Quality",&percent),Some(("explicit.stat_4".into(),0.8)));
        let shrine=vec![("Gain a random Shrine Buff for # seconds when you Blind a\nnon-Blinded Rare or Unique Enemy".into(),"explicit.stat_3653779134".into())];
        assert_eq!(match_stat(&mods[1],&shrine),Some(("explicit.stat_3653779134".into(),12.0)));
    }
    #[test] fn search_keeps_both_unique_modifiers(){
        let stats=vec![("Skills fire an additional Projectile".into(),"explicit.stat_74338099".into()),("Gain a random Shrine Buff for # seconds when you Blind a\nnon-Blinded Rare or Unique Enemy".into(),"explicit.stat_3653779134".into())];
        let mods=vec!["Skills fire an additional Projectile".into(),"Gain a random Shrine Buff for 15 seconds when you Blind a non-Blinded Rare or Unique Enemy".into()];
        let (url,count)=search_url("poe1","Covens","UNIQUE","The Covetous Dark","Eye Gouger",&mods,&stats).unwrap();
        assert_eq!(count,2);
        let code=url.rsplit('/').next().unwrap();let bytes=URL_SAFE_NO_PAD.decode(code).unwrap();let mut decoder=GzDecoder::new(bytes.as_slice());let mut query=String::new();decoder.read_to_string(&mut query).unwrap();
        let query:Value=serde_json::from_str(&query).unwrap();let filters=query["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(filters[0]["id"],"explicit.stat_74338099");
        assert_eq!(filters[1]["id"],"explicit.stat_3653779134");
        assert_eq!(filters[1]["value"]["min"],12.0);
    }
    #[test] fn identifies_the_unmatched_modifier(){
        let item=json!({"mods":["100% increased Explicit Modifier magnitudes","41% increased Cast Speed","56% increased Rarity of Items found"]});
        let stats=vec![("#% increased Cast Speed".into(),"explicit.cast".into()),("#% increased Rarity of Items found".into(),"explicit.rarity".into())];
        assert_eq!(selected_filters(&item,&[0,1,2],&stats).1,vec![0]);
    }
    #[test] fn matches_conversion_rarity_and_flask_mods(){
        let stats=vec![
            ("#% increased Rarity of Items found".into(),"pseudo.pseudo_increased_rarity".into()),
            ("#% of Physical Damage Converted to Cold Damage".into(),"explicit.stat_2133341901".into()),
            ("#% of Physical Damage Converted to Cold Damage".into(),"implicit.stat_2133341901".into()),
            ("#% reduced Flask Charges used".into(),"explicit.stat_644456512".into()),
        ];
        let gloves=json!({"mods":["30% of Physical Damage Converted to Cold Damage","35% of Physical Damage Converted to Cold Damage"],"mod_groups":["implicit","explicit"]});
        let (filters,unmatched)=selected_filters(&gloves,&[0,1],&stats);
        assert!(unmatched.is_empty());assert_eq!(filters[0]["id"],"implicit.stat_2133341901");assert_eq!(filters[1]["id"],"explicit.stat_2133341901");
        let old_gloves=json!({"mods":["30% of Physical Damage Converted to Cold Damage","35% of Physical Damage Converted to Cold Damage"]});
        assert!(selected_filters(&old_gloves,&[0,1],&stats).1.is_empty());
        let rarity=json!({"mods":["56% increased Rarity of Items found"]});
        assert_eq!(selected_filters(&rarity,&[0],&stats).0[0]["id"],"pseudo.pseudo_increased_rarity");
        let flask=json!({"mods":["10% reduced Charges per use"]});
        assert_eq!(selected_filters(&flask,&[0],&stats).0[0]["id"],"explicit.stat_644456512");
        let raw="Rarity: RARE\nTest Gloves\nWyvernscale Gauntlets\nImplicits: 1\n30% of Physical Damage Converted to Cold Damage\n35% of Physical Damage Converted to Cold Damage";
        assert_eq!(item_mod_groups(raw),["implicit","explicit"]);
    }
}
