use std::{io::{Read,Write},time::{Duration,Instant}};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
use flate2::{read::GzDecoder,write::GzEncoder,Compression};
use serde_json::{json,Value};
use windows::Win32::{Foundation::{HGLOBAL,HWND},System::{DataExchange::{CloseClipboard,GetClipboardData,GetClipboardSequenceNumber,OpenClipboard},Memory::{GlobalLock,GlobalSize,GlobalUnlock}},UI::{Input::KeyboardAndMouse::{GetAsyncKeyState,SendInput,INPUT,INPUT_0,INPUT_KEYBOARD,KEYBDINPUT,KEYEVENTF_KEYUP,VK_C,VK_CONTROL,VK_D,VK_MENU},WindowsAndMessaging::{GetForegroundWindow,GetWindowTextW}}};

const MAX_ITEM_TEXT:usize=32_000;

pub fn game_foreground()->bool{
    let hwnd=unsafe{GetForegroundWindow()};
    if hwnd.0.is_null(){return false}
    let mut buffer=[0u16;128];
    let count=unsafe{GetWindowTextW(hwnd,&mut buffer)};
    let title=String::from_utf16_lossy(&buffer[..count.max(0) as usize]);
    title=="Path of Exile"||title=="Path of Exile 2"
}

pub fn read_clipboard()->Result<String,String>{
    unsafe{
        OpenClipboard(Some(HWND::default())).map_err(|error|format!("Could not open clipboard: {error}"))?;
        let result=(||{
            let handle=GetClipboardData(13).map_err(|_|"Clipboard has no text".to_string())?;
            let memory=HGLOBAL(handle.0);
            let pointer=GlobalLock(memory) as *const u16;
            if pointer.is_null(){return Err("Could not read clipboard text".into())}
            let capacity=GlobalSize(memory)/2;
            let length=(0..capacity.min(MAX_ITEM_TEXT/2)).find(|index|*pointer.add(*index)==0);
            let text=length.map(|length|String::from_utf16_lossy(std::slice::from_raw_parts(pointer,length)));
            let _=GlobalUnlock(memory);
            text.ok_or_else(||"Clipboard text is too large".into())
        })();
        let _=CloseClipboard();
        result
    }
}

fn key(vk:windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY,up:bool)->INPUT{
    INPUT{r#type:INPUT_KEYBOARD,Anonymous:INPUT_0{ki:KEYBDINPUT{wVk:vk,dwFlags:if up{KEYEVENTF_KEYUP}else{Default::default()},..Default::default()}}}
}

fn copy_keys(held:bool,locked:bool)->(Vec<INPUT>,Vec<INPUT>){
    let mut release=vec![key(VK_D,true)];
    if locked{release.push(key(VK_MENU,true));}
    let copy=if held{vec![key(VK_C,false),key(VK_C,true)]}else{vec![key(VK_CONTROL,false),key(VK_C,false),key(VK_C,true),key(VK_CONTROL,true)]};
    (release,copy)
}

pub fn copy_game_item(locked:bool)->Result<String,String>{
    if !game_foreground(){return Err("Focus Path of Exile and hover an item".into())}
    let sequence=unsafe{GetClipboardSequenceNumber()};
    let held=unsafe{GetAsyncKeyState(VK_CONTROL.0 as i32)}<0;
    let (release,input)=copy_keys(held,locked);
    if unsafe{SendInput(&release,std::mem::size_of::<INPUT>() as i32)}!=release.len() as u32{return Err("Could not release the price check shortcut".into())}
    std::thread::sleep(Duration::from_millis(25));
    if unsafe{SendInput(&input,std::mem::size_of::<INPUT>() as i32)}!=input.len() as u32{return Err("Could not send the item copy shortcut".into())}
    let start=Instant::now();
    let mut copied_non_item=false;
    while start.elapsed()<Duration::from_millis(700){
        if unsafe{GetClipboardSequenceNumber()}!=sequence{
            if let Ok(text)=read_clipboard(){if parse_item(&text).is_ok(){return Ok(text)}copied_non_item=true;}
        }
        std::thread::sleep(Duration::from_millis(35));
    }
    if copied_non_item{Err("PoE copied text, but it was not recognized as an item. Try another item.".into())}
    else{Err("PoE did not update the clipboard. Hover an item and press Ctrl+D again.".into())}
}

#[derive(Clone,Debug)]
pub struct Item {pub title:String,pub base:String,pub rarity:String,pub mods:Vec<String>,pub mod_labels:Vec<String>,pub mod_values:Vec<String>,pub raw:String}

#[derive(Clone,Debug)]
pub struct SearchOptions {pub online:bool,pub currency:String,pub listed:String,pub stat_range:u8}

#[derive(Clone,Debug,PartialEq)]
pub struct ModifierValue {pub index:usize,pub min:Option<f64>,pub max:Option<f64>}

fn modifier_label(metadata:&str,value:&str)->String{
    if let Some(category)=metadata.split_once('—').map(|(_,category)|category.trim().trim_end_matches('}').trim()).filter(|category|!category.is_empty()){
        return category.rsplit(',').next().unwrap_or(category).trim().to_string()
    }
    let plain=value.split(" (").next().unwrap_or(value).trim();
    let rest=plain.split_once(' ').map(|(_,rest)|rest).unwrap_or(plain);
    rest.strip_prefix("to maximum ").or_else(||rest.strip_prefix("to ")).unwrap_or(rest).to_string()
}

fn modifier_value(value:&str)->String{
    let plain=value.split(" (").next().unwrap_or(value).trim();
    plain.replacen(" to maximum "," ",1).replacen(" to "," ",1).to_string()
}

pub fn parse_item(raw:&str)->Result<Item,String>{
    if raw.len()>MAX_ITEM_TEXT{return Err("Copied item text is too large".into())}
    let lines:Vec<_>=raw.lines().map(str::trim).collect();
    let rarity_index=lines.iter().position(|line|line.starts_with("Rarity: ")).ok_or("Copy an item from Path of Exile first")?;
    let rarity=lines[rarity_index].trim_start_matches("Rarity: ").trim().to_ascii_uppercase();
    let first=lines.get(rarity_index+1).copied().unwrap_or("").trim();
    if first.is_empty()||first=="--------"{return Err("Could not read the item name".into())}
    let second=lines.get(rarity_index+2).copied().unwrap_or("").trim();
    let base=if matches!(rarity.as_str(),"RARE"|"UNIQUE"|"RELIC"|"MAGIC")&&second!="--------"&&!second.is_empty(){second}else{first};
    let title=if matches!(rarity.as_str(),"UNIQUE"|"RELIC"){first}else{base};
    let mut mods=Vec::new();let mut mod_labels=Vec::new();let mut mod_values=Vec::new();let mut metadata="";
    for line in lines.iter().skip(rarity_index+if base==first{2}else{3}){
        if line.starts_with('{')&&line.contains("Modifier \"")&&line.ends_with('}') {metadata=line;continue}
        if line.is_empty()||*line=="--------"||line.starts_with("Item Level:")||line.starts_with("Requires ")||line.starts_with("Level:")||line.starts_with("Quality:")||line.starts_with("Sockets:")||line.starts_with("Armour:")||line.starts_with("Evasion:")||line.starts_with("Energy Shield:")||line.starts_with("Ward:")||line.starts_with("Physical Damage:")||line.starts_with("Elemental Damage:")||line.starts_with("Critical Strike Chance:")||line.starts_with("Attacks per Second:")||line.starts_with("Weapon Range:")||line.starts_with("Implicits:")||line.starts_with("Note:")||line.starts_with("Corrupted")||line.starts_with("Mirrored")||line.starts_with("Unidentified")||line.starts_with("Item Class:"){continue}
        if line.contains("(implicit)")||line.contains("(explicit)")||line.contains("(crafted)")||line.contains("(enchant)")||line.chars().any(|ch|ch.is_ascii_digit()){
            mods.push((*line).to_string());mod_labels.push(modifier_label(metadata,line));mod_values.push(modifier_value(line));metadata="";
        }
        if mods.len()>=30{break}
    }
    Ok(Item{title:title.into(),base:base.into(),rarity,mods,mod_labels,mod_values,raw:raw.into()})
}

fn query_from_url(url:&str)->Result<Value,String>{
    let code=reqwest::Url::parse(url).map_err(|_|"Invalid item search")?.path_segments().and_then(|mut parts|parts.next_back().map(str::to_string)).ok_or("Missing item search")?;
    let bytes=URL_SAFE_NO_PAD.decode(code.trim_end_matches('=')).map_err(|_|"Could not decode item search")?;
    let mut decoder=GzDecoder::new(bytes.as_slice());let mut data=Vec::new();
    decoder.by_ref().take(100_001).read_to_end(&mut data).map_err(|_|"Could not read item search")?;
    if data.len()>100_000{return Err("Item search is too large".into())}
    serde_json::from_slice(&data).map_err(|_|"Could not parse item search".into())
}

fn url_for_query(query:&Value,game:&str,league:&str)->Result<String,String>{
    let mut encoder=GzEncoder::new(Vec::new(),Compression::default());
    encoder.write_all(query.to_string().as_bytes()).map_err(|_|"Could not encode item search")?;
    let code=URL_SAFE_NO_PAD.encode(encoder.finish().map_err(|_|"Could not encode item search")?);
    let base=if game=="poe2"{"https://www.pathofexile.com/trade2/search/poe2"}else{"https://www.pathofexile.com/trade/search"};
    let mut url=reqwest::Url::parse(base).map_err(|_|"Could not construct item search")?;
    url.path_segments_mut().map_err(|_|"Could not construct item search")?.push(league).push(&code);
    Ok(url.to_string())
}

fn apply_stat_values(query:&mut Value,selected:&[usize],values:&[ModifierValue],range:u8){
    for (position,filter) in query["stats"][0]["filters"].as_array_mut().into_iter().flatten().enumerate(){
        let Some(index)=selected.get(position) else{continue};
        let override_value=values.iter().find(|value|value.index==*index);
        let original_min=filter["value"]["min"].as_f64();
        let original_max=filter["value"]["max"].as_f64();
        let spread=1.0-f64::from(range.min(50))/100.0;
        let default_min=original_min.map(|number|(number*spread*100.0).floor()/100.0);
        let default_max=original_max.map(|number|(number/spread*100.0).ceil()/100.0);
        if let Some(min)=override_value.and_then(|value|value.min).or(default_min){filter["value"]["min"]=json!(min);}
        if let Some(max)=override_value.and_then(|value|value.max).or(default_max){filter["value"]["max"]=json!(max);}
    }
}

pub fn check(item:&Item,game:&str,league:&str,selected:&[usize],values:&[ModifierValue],options:&SearchOptions)->Result<Value,String>{
    if !matches!(game,"poe1"|"poe2"){return Err("Select PoE1 or PoE2".into())}
    if league.is_empty()||league.len()>80||league.chars().any(|ch|matches!(ch,'/'|'\\'|'?'|'#')){return Err("Choose a valid trade league".into())}
    let item_value=json!({"game":game,"league":league,"title":item.title,"base":item.base,"mods":item.mods});
    let (base_url,_)=crate::shopping::selected_url(&item_value,selected).map_err(|error|error.message)?;
    let mut query=query_from_url(&base_url)?;
    query["status"]=json!({"option":if options.online{"online"}else{"any"}});
    if matches!(item.rarity.as_str(),"RARE"|"MAGIC") {query["filters"]["type_filters"]["filters"]["rarity"]=json!({"option":"nonunique"});}
    // The official trade filter's default is "Buyout or Fixed Price". An explicit
    // "priced" option is not supported by the API and can include no-price rows.
    if let Some(filters)=query["filters"]["trade_filters"]["filters"].as_object_mut(){filters.remove("sale_type");}
    if matches!(options.currency.as_str(),"chaos"|"divine"){query["filters"]["trade_filters"]["filters"]["price"]=json!({"option":options.currency});}
    if matches!(options.listed.as_str(),"1day"|"3days"|"1week"|"2weeks"|"1month"|"2months"){query["filters"]["trade_filters"]["filters"]["indexed"]=json!({"option":options.listed});}
    apply_stat_values(&mut query,selected,values,options.stat_range);
    let url=url_for_query(&query,game,league)?;
    let client=reqwest::blocking::Client::builder().user_agent("Prospero/0.7 (Path of Exile item price check)").timeout(Duration::from_secs(18)).build().map_err(|error|error.to_string())?;
    let endpoint=if game=="poe2"{format!("https://www.pathofexile.com/api/trade2/search/poe2/{league}")}else{format!("https://www.pathofexile.com/api/trade/search/{league}")};
    let response=client.post(endpoint).json(&json!({"query":query,"sort":{"price":"asc"}})).send().map_err(|_|"Could not reach the PoE trade search".to_string())?;
    if response.status().as_u16()==429{return Err("PoE trade is rate limiting searches. Try again shortly.".into())}
    let search=response.error_for_status().map_err(|error|format!("PoE trade rejected this search: {error}"))?.json::<Value>().map_err(|_|"Could not read PoE trade search results".to_string())?;
    let id=search["id"].as_str().ok_or("PoE trade returned no search ID")?;
    let ids:Vec<_>=search["result"].as_array().into_iter().flatten().filter_map(Value::as_str).take(10).collect();
    let mut listings=Vec::new();
    if !ids.is_empty(){
        let fetch_endpoint=if game=="poe2"{"https://www.pathofexile.com/api/trade2/fetch/"}else{"https://www.pathofexile.com/api/trade/fetch/"};
        let mut fetch=reqwest::Url::parse(&format!("{}{}",fetch_endpoint,ids.join(","))).map_err(|_|"Could not construct listing request")?;
        fetch.query_pairs_mut().append_pair("query",id);
        let response=client.get(fetch).send().map_err(|_|"Could not fetch PoE trade listings".to_string())?;
        if response.status().as_u16()==429{return Err("PoE trade is rate limiting listings. Try again shortly.".into())}
        let fetched=response.error_for_status().map_err(|error|format!("PoE trade rejected listing request: {error}"))?.json::<Value>().map_err(|_|"Could not read PoE trade listings".to_string())?;
        for row in fetched["result"].as_array().into_iter().flatten(){
            let price=&row["listing"]["price"];
            if price["amount"].is_null()||price["currency"].is_null(){continue}
            listings.push(json!({"amount":price["amount"],"currency":price["currency"],"seller":row["listing"]["account"]["name"],"indexed":row["listing"]["indexed"],"name":row["item"]["name"],"type":row["item"]["typeLine"],"icon":row["item"]["icon"]}));
        }
    }
    Ok(json!({"total":search["total"],"listings":listings,"url":url,"league":league}))
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn parses_rare_item(){let item=parse_item("Item Class: Amulets\nRarity: Rare\nDoom Beads\nTurquoise Amulet\n--------\nItem Level: 84\n--------\n+45 to maximum Life (explicit)\n+38% to Fire Resistance (explicit)\n").unwrap();assert_eq!(item.title,"Turquoise Amulet");assert_eq!(item.mods.len(),2);}
    #[test]fn parses_unique_item(){let item=parse_item("Item Class: Amulets\nRarity: Unique\nAstramentis\nOnyx Amulet\n--------\n").unwrap();assert_eq!(item.title,"Astramentis");assert_eq!(item.base,"Onyx Amulet");}
    #[test]fn modifier_metadata_becomes_short_label(){let item=parse_item("Rarity: Rare\nStorm Wrap\nVaal Regalia\n--------\n{ Prefix Modifier \"Shining\" (Tier: 4) — Defences, Energy Shield }\n+37 to maximum Energy Shield\n").unwrap();assert_eq!(item.mods,vec!["+37 to maximum Energy Shield"]);assert_eq!(item.mod_labels,vec!["Energy Shield"]);assert_eq!(item.mod_values,vec!["+37 Energy Shield"]);}
    #[test]fn rejects_non_item(){assert!(parse_item("some clipboard text").is_err());}
    #[test]fn releases_trigger_before_copy(){
        let (release,copy)=copy_keys(true,true);
        let keys=|inputs:&Vec<INPUT>|inputs.iter().map(|input|unsafe{(input.Anonymous.ki.wVk.0,input.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP))}).collect::<Vec<_>>();
        assert_eq!(keys(&release),vec![(VK_D.0,true),(VK_MENU.0,true)]);
        assert_eq!(keys(&copy),vec![(VK_C.0,false),(VK_C.0,true)]);
    }
    #[test]fn selected_modifier_values_override_range(){
        let mut query=json!({"stats":[{"filters":[{"value":{"min":40,"max":40}},{"value":{"min":20,"max":20}}]}]});
        apply_stat_values(&mut query,&[2,5],&[ModifierValue{index:5,min:Some(18.0),max:Some(23.0)}],2);
        assert_eq!(query["stats"][0]["filters"][1]["value"],json!({"min":18.0,"max":23.0}));
        assert_eq!(query["stats"][0]["filters"][0]["value"],json!({"min":39.2,"max":40.82}));
    }
}
