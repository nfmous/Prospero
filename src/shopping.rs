use std::{collections::HashMap,io::{Read,Write},time::Duration};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
use flate2::{read::ZlibDecoder,write::GzEncoder,Compression};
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
    let mods=lines.iter().skip(if base==name{2}else{3}).filter(|line|{
        !line.starts_with("Item Level:") && !line.starts_with("Quality:") && !line.starts_with("Sockets:") && !line.starts_with("Level:") && !line.starts_with("Implicits:") && !line.starts_with("Requires ") && !line.starts_with("Corrupted") && !line.starts_with("Mirrored") && !line.starts_with("Variant:") && !line.starts_with("--------") && line.chars().any(|c|c.is_ascii_digit())
    }).take(20).map(|line|line.to_string()).collect();
    Some((rarity.into(),title,base,mods))
}
fn trade_stats(game:&str)->Vec<(String,String)>{
    let endpoint=if game=="poe2"{"https://www.pathofexile.com/api/trade2/data/stats"}else{"https://www.pathofexile.com/api/trade/data/stats"};
    let Ok(client)=reqwest::blocking::Client::builder().timeout(Duration::from_secs(8)).build() else{return Vec::new()};
    let Ok(response)=client.get(endpoint).send().and_then(|response|response.error_for_status()) else{return Vec::new()};
    let Ok(data)=response.json::<Value>() else{return Vec::new()};
    data.get("result").and_then(Value::as_array).into_iter().flatten().filter(|group|group.get("label").and_then(Value::as_str)==Some("Explicit"))
        .flat_map(|group|group.get("entries").and_then(Value::as_array).into_iter().flatten())
        .filter_map(|entry|Some((entry.get("text")?.as_str()?.to_string(),entry.get("id")?.as_str()?.to_string()))).collect()
}
fn match_stat(line:&str,stats:&[(String,String)])->Option<(String,f64)>{
    let mut line=line.trim();
    while line.starts_with('{') {let end=line.find('}')?;line=line[end+1..].trim_start();}
    let line=line.split('{').next()?.trim();
    let start=line.find(|c:char|c.is_ascii_digit())?;
    let end=start+line[start..].find(|c:char|!c.is_ascii_digit() && c!='.')?;
    let value=line[start..end].parse::<f64>().ok()?;
    if value<=0.0 || value>100_000.0{return None}
    let pattern=format!("{}#{}",&line[..start],&line[end..]).replace("{crafted}","").replace("{fractured}","");
    let normalized=pattern.replace(" ","").to_ascii_lowercase();
    stats.iter().find(|(text,_)|text.replace(' ',"").to_ascii_lowercase()==normalized).map(|(_,id)|(id.clone(),(value*0.8*10.0).floor()/10.0))
}
fn search_url(game:&str,league:&str,rarity:&str,name:&str,base:&str,mods:&[String],stats:&[(String,String)])->Result<(String,usize),String>{
    let mut filters=Vec::new();
    if rarity!="UNIQUE" && rarity!="RELIC" {for line in mods {if let Some((id,min))=match_stat(line,stats){if !filters.iter().any(|v:&Value|v["id"]==id){filters.push(json!({"id":id,"value":{"min":min}}));}if filters.len()==4{break}}}}
    let matched_mods=filters.len();
    let mut query=json!({"status":{"option":"any"},"stats":[{"type":"and","filters":filters}]});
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
    Ok((url.to_string(),matched_mods))
}
pub fn import(input:&str,league:&str)->Result<(String,Vec<Value>),String>{
    let input=resolve_input(input)?;
    let xml=decode_build(&input)?;
    let doc=roxmltree::Document::parse(&xml).map_err(|_|"Could not parse PoB XML".to_string())?;
    let game=match doc.root_element().tag_name().name(){"PathOfBuilding"=>"poe1","PathOfBuilding2"=>"poe2",_=>return Err("This is not a PoB or PoB2 build".into())};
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
        let (url,matched_mods)=search_url(game,league,&rarity,name,&base,&mods,&stats)?;
        result.push(json!({"game":game,"slot":slot_name,"title":title,"base":base,"mods":mods,"matched_mods":matched_mods,"league":league,"url":url,"acquired":false}));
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
        let mods:Vec<String>=item.get("mods").and_then(Value::as_array).into_iter().flatten().filter_map(|v|v.as_str().map(str::to_string)).collect();
        let rarity=if title!=base{"UNIQUE"}else{"RARE"};
        let stats=if game=="poe2"{&poe2}else{&poe1};
        if let Ok((url,count))=search_url(game,&league,rarity,title,base,&mods,stats){item["url"]=json!(url);item["matched_mods"]=json!(count);item["league"]=json!(league);updated+=1;}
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
}
