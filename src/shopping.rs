use std::{collections::HashMap,io::{Read,Write},sync::{Mutex,OnceLock},time::{Duration,Instant}};
use base64::{engine::general_purpose::{STANDARD,URL_SAFE_NO_PAD},Engine};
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
fn core_stat(line:&str)->bool{
    ["Armour:","Evasion:","Energy Shield:","Ward:","Block:","Physical Damage:","Elemental Damage:","Chaos Damage:","Critical Strike Chance:","Attacks per Second:","Weapon Range:","Quality:","Sockets:","Requires "].iter().any(|prefix|line.starts_with(prefix))
}
fn item_core_stats(raw:&str)->Vec<String>{
    raw.lines().map(str::trim).filter(|line|core_stat(line)).take(12).map(str::to_string).collect()
}
fn split_known_mod(line:&str)->Option<(&str,&str)>{
    let marker=" nearby Enemies have ";
    let index=line.find(marker)?;
    let mut first=line[..index].trim();
    while first.starts_with('{'){first=first.split_once('}')?.1.trim_start()}
    if first!="Gain Accuracy Rating equal to your Strength"{return None}
    Some((&line[..index],line[index+1..].trim()))
}
fn wrapped_mod_line(previous:&str,line:&str)->bool{
    if previous.ends_with("Melee")&&line.starts_with("Physical Damage per "){return true}
    if !line.chars().next().is_some_and(char::is_lowercase){return false}
    [" a"," an"," the"," of"," to"," for"," with"," per"," and"," or"," at"," on"," in"," by"].iter().any(|ending|previous.ends_with(ending))
}
pub(crate) fn item_icon(game:&str,title:&str,base:&str)->Option<String>{
    if game!="poe1"{return None}
    static ICONS:OnceLock<Value>=OnceLock::new();
    let icons=ICONS.get_or_init(||serde_json::from_str(include_str!("shopping_icons_poe1.json")).unwrap_or(Value::Null));
    let path=icons["unique"][title].as_str().or_else(||icons["base"][base].as_str())?;
    Some(format!("https://web.poecdn.com/image/{path}?scale=1"))
}
pub fn enrich_item_view(item:&mut Value){
    if item.get("icon").and_then(Value::as_str).is_none(){
        if let (Some(game),Some(title),Some(base))=(item["game"].as_str(),item["title"].as_str(),item["base"].as_str()){
            if let Some(icon)=item_icon(game,title,base){item["icon"]=json!(icon);}
        }
    }
}
fn clean_mods<'a>(lines:impl IntoIterator<Item=&'a str>)->Vec<String>{
    let mut result:Vec<String>=Vec::new();
    for line in lines {
        let line=line.trim();
        if is_item_metadata(line){continue}
        if result.last().is_some_and(|previous|wrapped_mod_line(previous,line)){result.last_mut().unwrap().push(' ');result.last_mut().unwrap().push_str(line);continue}
        if let Some((first,second))=split_known_mod(line){for part in [first,second]{if result.len()<30{result.push(part.to_string())}}}
        else if result.len()<30{result.push(line.to_string());}
    }
    result
}
fn is_item_metadata(line:&str)->bool{
    line.is_empty() || ["Unique ID:","LevelReq:","Item Level:","Quality:","Sockets:","Level:","Implicits:","Requires ","Corrupted","Mirrored","Variant:","--------","Evasion:","Energy Shield:","Armour:","Ward:","Block:","Physical Damage:","Elemental Damage:","Chaos Damage:","Critical Strike Chance:","Attacks per Second:","Weapon Range:","Catalyst:","CatalystQuality:","Searing Exarch Item","Eater of Worlds Item","Fractured Item","Synthesised Item","Shaper Item","Elder Item","Crusader Item","Redeemer Item","Hunter Item","Warlord Item"].iter().any(|prefix|line.starts_with(prefix)) || line.contains("BasePercentile:")
}
fn item_mod_groups(raw:&str)->Vec<String>{
    let mut groups=Vec::new();let mut implicits=0usize;
    let mut previous=String::new();
    let lines:Vec<_>=raw.lines().map(str::trim).filter(|line|!line.is_empty()).collect();
    let skip=if lines.first().is_some_and(|line|line.starts_with("Rarity: ")){if lines.get(1)==lines.get(2){2}else{3}}else{0};
    for line in lines.into_iter().skip(skip){
        if let Some(count)=line.strip_prefix("Implicits:"){implicits=count.trim().parse().unwrap_or(0);continue}
        if is_item_metadata(line){continue}
        if !previous.is_empty()&&wrapped_mod_line(&previous,line){previous.push(' ');previous.push_str(line);continue}
        let group=if line.starts_with("{crafted}"){"crafted"}else if line.starts_with("{fractured}"){"fractured"}else if line.starts_with("{enchant}"){"enchant"}else if implicits>0{"implicit"}else{"explicit"};
        let count=if split_known_mod(line).is_some(){2}else{1};
        for _ in 0..count {groups.push(group.into());if implicits>0{implicits-=1}}
        previous=line.to_string();
        if groups.len()>=30{break}
    }
    groups
}
pub fn normalize_item_mods(item:&mut Value){
    let Some(old)=item.get("mods").and_then(Value::as_array) else{return};
    let old:Vec<String>=old.iter().filter_map(Value::as_str).map(str::to_string).collect();
    if item.get("core_stats").and_then(Value::as_array).is_none(){item["core_stats"]=json!(item_core_stats(&old.join("\n")));}
    let cleaned=clean_mods(old.iter().map(String::as_str));
    if old!=cleaned {
        let mut used=std::collections::HashSet::new();
        let mapping:HashMap<usize,usize>=old.iter().enumerate().filter_map(|(old_index,line)|{
            let new_index=cleaned.iter().enumerate().find(|(index,cleaned_line)|!used.contains(index)&&*cleaned_line==line).map(|(index,_)|index)?;
            used.insert(new_index);Some((old_index,new_index))
        }).collect();
        let previous_groups=item["mod_groups"].as_array().cloned().unwrap_or_default();
        let mut groups=vec!["explicit".to_string();cleaned.len()];
        for (old_index,new_index) in &mapping {if let Some(group)=previous_groups.get(*old_index).and_then(Value::as_str).or_else(||tagged_mod_group(&old[*old_index])){groups[*new_index]=group.to_string()}}
        let previous_selected:Vec<usize>=item["selected_mods"].as_array().into_iter().flatten().filter_map(Value::as_u64).filter_map(|index|usize::try_from(index).ok()).collect();
        let selected:Vec<usize>=previous_selected.iter().filter_map(|index|mapping.get(index).copied()).collect();
        if selected.len()!=previous_selected.len(){item["reviewed"]=json!(false)}
        item["mods"]=json!(cleaned);item["mod_groups"]=json!(groups);item["selected_mods"]=json!(selected);
    }
    enrich_item_view(item);
}
pub(crate) fn trade_stats(game:&str)->Vec<(String,String)>{
    static CACHE:OnceLock<Mutex<HashMap<String,(Instant,Vec<(String,String)>)>>>=OnceLock::new();
    let cache=CACHE.get_or_init(||Mutex::new(HashMap::new()));
    if let Ok(cache)=cache.lock(){if let Some((when,stats))=cache.get(game){if when.elapsed()<Duration::from_secs(3600){return stats.clone()}}}
    let endpoint=if game=="poe2"{"https://www.pathofexile.com/api/trade2/data/stats"}else{"https://www.pathofexile.com/api/trade/data/stats"};
    let Ok(client)=reqwest::blocking::Client::builder().user_agent("Prospero/1.0 (Path of Exile trade search)").timeout(Duration::from_secs(15)).build() else{return Vec::new()};
    let Ok(response)=client.get(endpoint).send().and_then(|response|response.error_for_status()) else{return Vec::new()};
    let Ok(data)=response.json::<Value>() else{return Vec::new()};
    let mut stats:Vec<(String,String)>=data.get("result").and_then(Value::as_array).into_iter().flatten()
        .flat_map(|group|group.get("entries").and_then(Value::as_array).into_iter().flatten())
        .filter(|entry|entry.get("option").is_none())
        .filter_map(|entry|Some((entry.get("text")?.as_str()?.to_string(),entry.get("id")?.as_str()?.to_string()))).collect();
    if game!="poe2"{
        let ids:std::collections::HashSet<String>=stats.iter().map(|(_,id)|id.clone()).collect();
        let aliases:Vec<(String,String)>=serde_json::from_str(include_str!("trade_stat_aliases_poe1.json")).unwrap_or_default();
        let aliases:Vec<_>=aliases.into_iter().filter(|(_,id)|ids.contains(id.as_str())).collect();
        stats.extend(aliases);
        stats.extend([
            ("Trigger a Socketed Spell when you Use a Skill, with a 8 second Cooldown".into(),"crafted.stat_3079007202".into()),
            ("Spells Triggered this way have 150% more Cost".into(),"crafted.stat_3079007202".into()),
            ("#% increased Rarity of Items found during Effect".into(),"crafted.stat_3251705960".into()),
        ].into_iter().filter(|(_,id):&(String,String)|ids.contains(id.as_str())));
    }
    if let Ok(mut cache)=cache.lock(){cache.insert(game.into(),(Instant::now(),stats.clone()));}
    stats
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
fn stat_line(line:&str)->Option<String>{
    let mut line=line.trim();
    while line.starts_with('{'){let end=line.find('}')?;line=line[end+1..].trim_start();}
    let line=line.split('{').next()?.trim();
    let mut normalized:String=line.chars().filter(|c|!c.is_whitespace()).flat_map(char::to_lowercase).collect();
    if normalized.ends_with("reducedchargesperuse") {normalized=normalized.replace("reducedchargesperuse","reducedflaskchargesused");}
    Some(normalized)
}
fn tagged_mod_group(line:&str)->Option<&'static str>{
    let line=line.trim_start();
    if line.starts_with("{crafted}"){Some("crafted")}
    else if line.starts_with("{fractured}"){Some("fractured")}
    else if line.starts_with("{enchant}"){Some("enchant")}
    else{None}
}
#[cfg(test)]
fn template_value(line:&str,template:&str)->Option<f64>{
    let line=stat_line(line)?;
    template_value_prepared(&line,&normalize_template(template))
}
fn normalize_template(template:&str)->String{template.chars().filter(|c|!c.is_whitespace()).flat_map(char::to_lowercase).collect()}
fn template_value_prepared(line:&str,template:&str)->Option<f64>{
    let mut source=line.chars().peekable();
    let mut first=None;
    let mut slots=0;
    let mut characters=template.chars().peekable();
    while let Some(character)=characters.next(){
        if character=='+'&&characters.peek()==Some(&'#'){continue}
        if character!='#'{if source.next()!=Some(character){return None}continue}
        slots+=1;
        let mut value=String::new();
        if source.peek().is_some_and(|c|*c=='+'||*c=='-'){value.push(source.next()?);}
        while source.peek().is_some_and(|c|c.is_ascii_digit()||*c=='.'||*c==','){
            let next=source.next()?;if next!=','{value.push(next)}
        }
        if !value.chars().any(|c|c.is_ascii_digit()){return None}
        let parsed=value.parse::<f64>().ok()?;
        if !parsed.is_finite()||parsed.abs()>100_000.0{return None}
        if first.is_none(){first=Some(parsed)}
    }
    if source.next().is_some(){return None}
    let value=first.unwrap_or(0.0);
    // Trade's numeric filter is a single scalar. A two-number displayed range
    // cannot safely be reduced to its first number, so retain the stat ID only.
    Some(if slots!=1{0.0}else if value>0.0{(value*0.8*10.0).floor()/10.0}else if value<0.0{(value*0.8*10.0).ceil()/10.0}else{0.0})
}
fn negative_word_variant(line:&str,from:&str,to:&str)->Option<String>{
    let number=line.strip_suffix(from)?.strip_suffix('%')?.trim_start_matches('+');
    if number.is_empty()||!number.chars().all(|c|c.is_ascii_digit()||c=='.'){return None}
    Some(format!("-{number}%{to}"))
}
struct PreparedStat { template:String, id:String }
fn prepare_stats(stats:&[(String,String)])->Vec<PreparedStat>{stats.iter().map(|(text,id)|PreparedStat{template:normalize_template(text),id:id.clone()}).collect()}
fn matching_stats_for_base_prepared(line:&str,stats:&[PreparedStat],base:Option<&str>)->Vec<(String,f64)>{
    let Some(normalized)=stat_line(line) else{return Vec::new()};
    let mut variants=vec![normalized.clone()];
    if normalized.starts_with("grantslevel")&&normalized.ends_with("skill"){variants.push(normalized.trim_end_matches("skill").to_string())}
    if normalized.starts_with("nearbyenemieshave"){variants.push(normalized.replacen("nearbyenemieshave","enemieswithin6metreshave",1))}
    if let Some(alias)=negative_word_variant(&normalized,"reducedmovementspeed","increasedmovementspeed"){variants.push(alias)}
    if base.is_some_and(|base|base.to_ascii_lowercase().contains("flask")){
        if let Some(alias)=negative_word_variant(&normalized,"reducedduration","increasedduration"){variants.push(alias)}
        if let Some(alias)=negative_word_variant(&normalized,"lessduration","moreduration"){variants.push(alias)}
    }
    if base.is_some_and(|base|{let base=base.to_ascii_lowercase();base.contains("shield")||base.contains("buckler")})&&normalized.ends_with("%chancetoblock"){
        variants.push(format!("{normalized}(shields)"));
    }
    let mut found=Vec::new();let mut seen=std::collections::HashSet::new();
    for variant in variants {for stat in stats {if let Some(bound)=template_value_prepared(&variant,&stat.template){if seen.insert(stat.id.as_str()){found.push((stat.id.clone(),bound))}}}}
    found
}
#[cfg(test)]
fn matching_stats_for_base(line:&str,stats:&[(String,String)],base:Option<&str>)->Vec<(String,f64)>{
    matching_stats_for_base_prepared(line,&prepare_stats(stats),base)
}
#[cfg(test)]
fn matching_stats(line:&str,stats:&[(String,String)])->Vec<(String,f64)>{
    matching_stats_for_base(line,stats,None)
}
#[cfg(test)]
fn match_stat(line:&str,stats:&[(String,String)])->Option<(String,f64)>{
    matching_stats(line,stats).into_iter().next()
}
fn search_url_prepared(game:&str,league:&str,rarity:&str,name:&str,base:&str,mods:&[String],groups:&[String],stats:&[PreparedStat])->Result<(String,usize),String>{
    let mut filters=Vec::new();
    for (index,line) in mods.iter().enumerate(){
        let candidates=matching_stats_for_base_prepared(line,stats,Some(base));
        let preferred=groups.get(index).map(String::as_str).unwrap_or("explicit");
        let chosen=candidates.iter().find(|(id,_)|id.starts_with(&format!("{preferred}."))&&!filters.iter().any(|v:&Value|v["id"]==*id))
            .or_else(||candidates.iter().find(|(id,_)|!filters.iter().any(|v:&Value|v["id"]==*id)));
        if let Some((id,min))=chosen {filters.push(stat_filter(id,*min));}
        if filters.len()==4{break}
    }
    let matched_mods=filters.len();
    let url=search_url_from_filters(game,league,rarity,name,base,&filters)?;
    Ok((url,matched_mods))
}
#[cfg(test)]
fn search_url(game:&str,league:&str,rarity:&str,name:&str,base:&str,mods:&[String],groups:&[String],stats:&[(String,String)])->Result<(String,usize),String>{
    search_url_prepared(game,league,rarity,name,base,mods,groups,&prepare_stats(stats))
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
fn stat_filter(id:&str,bound:f64)->Value{
    if bound>0.0{json!({"id":id,"value":{"min":bound}})}
    else if bound<0.0{json!({"id":id,"value":{"max":bound}})}
    else{json!({"id":id})}
}
fn selected_filters_prepared(item:&Value,selected:&[usize],stats:&[PreparedStat])->(Vec<Value>,Vec<usize>){
    let mut seen=std::collections::HashSet::new();let mut filters=Vec::new();let mut unmatched=Vec::new();
    for index in selected {
        let Some(line)=item["mods"].get(*index).and_then(Value::as_str) else{unmatched.push(*index);continue};
        let candidates=matching_stats_for_base_prepared(line,stats,item["base"].as_str());
        let pattern=stat_pattern(line).map(|(pattern,_)|pattern);
        let duplicated=pattern.as_ref().is_some_and(|pattern|selected.iter().filter(|other|item["mods"].get(**other).and_then(Value::as_str).and_then(stat_pattern).is_some_and(|(other,_)|other==*pattern)).count()>1);
        let preferred=item["mod_groups"].get(*index).and_then(Value::as_str).or_else(||tagged_mod_group(line)).unwrap_or(if duplicated{"implicit"}else{"explicit"});
        let chosen=candidates.iter().find(|(id,_)|id.starts_with(&format!("{preferred}."))&&!seen.contains(id)).or_else(||candidates.iter().find(|(id,_)|!seen.contains(id)));
        if let Some((id,min))=chosen {seen.insert(id.clone());filters.push(stat_filter(id,*min));}
        else if candidates.iter().any(|(id,_)|id=="crafted.stat_3079007202"&&seen.contains(id))
            && line.trim_start_matches("{crafted}").trim()=="Spells Triggered this way have 150% more Cost" {}
        else{unmatched.push(*index)}
    }
    (filters,unmatched)
}
pub fn unmatched_modifiers(item:&Value)->Vec<usize>{
    let Some(game)=item["game"].as_str().filter(|game|matches!(*game,"poe1"|"poe2")) else{return Vec::new()};
    let stats=prepare_stats(&trade_stats(game));
    if stats.is_empty(){return Vec::new()}
    (0..item["mods"].as_array().map_or(0,Vec::len)).filter(|index|!selected_filters_prepared(item,&[*index],&stats).1.is_empty()).collect()
}
#[cfg(test)]
fn selected_filters(item:&Value,selected:&[usize],stats:&[(String,String)])->(Vec<Value>,Vec<usize>){
    selected_filters_prepared(item,selected,&prepare_stats(stats))
}
pub fn selected_url(item:&Value,selected:&[usize])->Result<(String,usize),ModifierSelectionError>{
    let error=|message:&str|ModifierSelectionError{message:message.into(),unmatched:Vec::new()};
    let game=item["game"].as_str().ok_or_else(||error("Missing game"))?;
    let base=item["base"].as_str().ok_or_else(||error("Missing base"))?;
    let title=item["title"].as_str().ok_or_else(||error("Missing title"))?;
    let league=item["league"].as_str().unwrap_or("Standard");
    let rarity=if title!=base{"UNIQUE"}else{"RARE"};
    let stats=prepare_stats(&trade_stats(game));
    if !selected.is_empty() && stats.is_empty(){return Err(error("Could not load trade modifiers. Try again in a moment."))}
    let (filters,unmatched)=selected_filters_prepared(item,selected,&stats);
    if !unmatched.is_empty(){return Err(ModifierSelectionError{message:format!("Only {} of {} selected modifiers match trade filters. Choose supported modifiers.",selected.len()-unmatched.len(),selected.len()),unmatched})}
    let url=search_url_from_filters(game,league,rarity,title,base,&filters).map_err(|message|error(&message))?;
    Ok((url,filters.len()))
}
pub fn base_url(item:&Value)->Result<String,String>{
    let game=item["game"].as_str().filter(|game|matches!(*game,"poe1"|"poe2")).ok_or("Missing game")?;
    let base=item["base"].as_str().filter(|base|!base.is_empty()).ok_or("Missing item base")?;
    let league=item["league"].as_str().unwrap_or("Standard");
    search_url_from_filters(game,league,"RARE","",base,&[])
}
pub fn buyout_url(input:&str)->Option<String>{
    let mut url=reqwest::Url::parse(input).ok()?;
    if url.scheme()!="https"||url.host_str()!=Some("www.pathofexile.com"){return None}
    let segments:Vec<_>=url.path_segments()?.collect();
    if !matches!(segments.as_slice(),["trade","search",_,_]|["trade2","search","poe2",_,_]){return None}
    let code=segments.last()?;
    let bytes=URL_SAFE_NO_PAD.decode(code.trim_end_matches('=')).ok()?;
    let decoder=GzDecoder::new(bytes.as_slice());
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
pub fn import_better_trading(input:&str,league:&str)->Result<(String,Vec<Value>),String>{
    if input.len()>MAX_IMPORT{return Err("Better Trading export is too large".into())}
    let mut groups=Vec::new();
    for line in input.lines().map(str::trim).filter(|line|!line.is_empty()&&!line.chars().all(|ch|ch=='-')){
        let encoded=line.strip_prefix("3:").ok_or("Expected a Better Trading export code starting with 3:")?;
        let bytes=STANDARD.decode(encoded).or_else(|_|URL_SAFE_NO_PAD.decode(encoded.trim_end_matches('='))).map_err(|_|"Could not decode Better Trading export".to_string())?;
        if bytes.len()>MAX_IMPORT{return Err("Better Trading export is too large".into())}
        let group:Value=serde_json::from_slice(&bytes).map_err(|_|"Could not parse Better Trading export".to_string())?;
        let title=group.get("tit").and_then(Value::as_str).map(str::trim).filter(|title|!title.is_empty()&&title.len()<=100).ok_or("Better Trading list has no title")?;
        let trades=group.get("trs").and_then(Value::as_array).ok_or("Better Trading list has no searches")?;
        groups.push((title.to_string(),trades.clone()));
    }
    if groups.is_empty(){return Err("Paste a Better Trading export code or select a TXT file".into())}
    let game="poe1";
    let league=if league.trim().is_empty(){current_league(game)?}else{league.trim().to_string()};
    if league.len()>80||league.contains('/')||league.contains('\\'){return Err("Invalid trade league".into())}
    let mut result=Vec::new();
    for (group,trades) in groups{
        for trade in trades{
            let Some(title)=trade.get("tit").and_then(Value::as_str).map(str::trim).filter(|title|!title.is_empty()&&title.len()<=200) else{continue};
            let Some(loc)=trade.get("loc").and_then(Value::as_str) else{continue};
            let Some(code)=loc.strip_prefix("1:search:").filter(|code|!code.is_empty()&&code.len()<=1800&&code.bytes().all(|ch|ch.is_ascii_alphanumeric()||ch==b'-'||ch==b'_'||ch==b'=')) else{continue};
            let mut url=reqwest::Url::parse("https://www.pathofexile.com/trade/search").unwrap();
            url.path_segments_mut().unwrap().push(&league).push(code);
            result.push(json!({"game":game,"slot":"Manual","title":title,"base":"","mods":[],"url":url.to_string(),"league":league,"acquired":false,"custom_link":true,"category":format!("Better Trading · {group}")}));
            if result.len()>=300{break}
        }
        if result.len()>=300{break}
    }
    if result.is_empty(){return Err("No supported trade searches in Better Trading export".into())}
    Ok((game.into(),result))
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
    let stats=prepare_stats(&trade_stats(game));
    let mut result=Vec::new();
    for slot in set.children().filter(|node|node.has_tag_name("Slot")) {
        let Some(raw)=slot.attribute("itemId").and_then(|id|by_id.get(id)) else{continue};
        let Some((rarity,title,base,mods))=item_details(raw) else{continue};
        let slot_name=slot.attribute("name").unwrap_or("Item");
        let name=if matches!(rarity.as_str(),"UNIQUE"|"RELIC"){title.as_str()}else{""};
        let mod_groups=item_mod_groups(raw);
        let (url,matched_mods)=search_url_prepared(game,&league,&rarity,name,&base,&mods,&mod_groups,&stats)?;
        let corrupted=raw.lines().any(|line|line.trim()=="Corrupted");
        let mut item=json!({"game":game,"slot":slot_name,"title":title,"base":base,"rarity":rarity,"corrupted":corrupted,"mods":mods,"mod_groups":mod_groups,"core_stats":item_core_stats(raw),"matched_mods":matched_mods,"league":league,"url":url,"acquired":false,"reviewed":false,"selected_mods":[]});
        enrich_item_view(&mut item);
        result.push(item);
        if result.len()>=100{break}
    }
    if result.is_empty(){return Err("The active PoB item set has no equipped items".into())}
    Ok((game.into(),result))
}

pub fn regenerate(items:&mut [Value])->usize{
    let poe1=prepare_stats(&trade_stats("poe1"));let poe2=prepare_stats(&trade_stats("poe2"));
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
        let (filters,unmatched)=selected_filters_prepared(item,&selected,stats);
        if unmatched.is_empty(){if let Ok(url)=search_url_from_filters(game,&league,rarity,title,base,&filters){item["url"]=json!(url);item["matched_mods"]=json!(filters.len());item["league"]=json!(league);updated+=1;}}
    }
    updated
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn imports_better_trading_groups_and_searches(){
        let first=STANDARD.encode(json!({"tit":"Mapping","trs":[{"tit":"Maps","loc":"1:search:abc123"}]}).to_string());
        let second=STANDARD.encode(json!({"tit":"Gems","trs":[{"tit":"Vaal Haste","loc":"1:search:def456"}]}).to_string());
        let input=format!("3:{first}\n--------------------\n3:{second}");
        let (game,items)=import_better_trading(&input,"Standard").unwrap();
        assert_eq!(game,"poe1");assert_eq!(items.len(),2);
        assert_eq!(items[0]["category"],"Better Trading · Mapping");
        assert_eq!(items[1]["title"],"Vaal Haste");
        assert_eq!(items[1]["url"],"https://www.pathofexile.com/trade/search/Standard/def456");
        assert!(import_better_trading("3:not-base64","Standard").is_err());
    }
    #[test] fn parses_active_item_set(){
        let xml=r#"<PathOfBuilding><Items activeItemSet="2"><Item id="1">Rarity: UNIQUE&#10;Headhunter&#10;Leather Belt</Item><Item id="2">Rarity: RARE&#10;Doom Band&#10;Two-Stone Ring&#10;+35% to Fire Resistance</Item><ItemSet id="1"><Slot name="Belt" itemId="1"/></ItemSet><ItemSet id="2"><Slot name="Ring 1" itemId="2"/></ItemSet></Items></PathOfBuilding>"#;
        let (game,items)=import(xml,"Standard").unwrap();assert_eq!(game,"poe1");assert_eq!(items.len(),1);assert_eq!(items[0]["slot"],"Ring 1");assert_eq!(items[0]["base"],"Two-Stone Ring");
        let code=items[0]["url"].as_str().unwrap().rsplit('/').next().unwrap();let bytes=URL_SAFE_NO_PAD.decode(code).unwrap();let mut decoder=flate2::read::GzDecoder::new(bytes.as_slice());let mut query=String::new();decoder.read_to_string(&mut query).unwrap();assert!(query.contains("Two-Stone Ring"));
    }
    #[test] fn imports_item_rarity_and_corruption(){
        let xml=r#"<PathOfBuilding><Items activeItemSet="1"><Item id="1">Rarity: MAGIC&#10;Glacial Opal Wand&#10;Opal Wand</Item><Item id="2">Rarity: UNIQUE&#10;Rathpith Globe&#10;Titanium Spirit Shield&#10;Corrupted</Item><ItemSet id="1"><Slot name="Weapon 1" itemId="1"/><Slot name="Weapon 2" itemId="2"/></ItemSet></Items></PathOfBuilding>"#;
        let (_,items)=import(xml,"Standard").unwrap();
        assert_eq!(items.len(),2);
        assert_eq!(items[0]["rarity"],"MAGIC");
        assert_eq!(items[0]["corrupted"],false);
        assert_eq!(items[1]["rarity"],"UNIQUE");
        assert_eq!(items[1]["corrupted"],true);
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
        assert_eq!(match_stat("Adds 43 to 61 Physical Damage",&stats),Some(("explicit.stat_2".into(),0.0)));
        let percent=vec![("#% increased Area of Effect".into(),"explicit.stat_3".into()),("Grants #% increased Area of Effect per #% Quality".into(),"explicit.stat_4".into())];
        assert_eq!(match_stat("15% increased Area of Effect",&percent),Some(("explicit.stat_3".into(),12.0)));
        assert_eq!(match_stat("Grants 1% increased Area of Effect per 4% Quality",&percent),Some(("explicit.stat_4".into(),0.0)));
        let shrine=vec![("Gain a random Shrine Buff for # seconds when you Blind a\nnon-Blinded Rare or Unique Enemy".into(),"explicit.stat_3653779134".into())];
        assert_eq!(match_stat(&mods[1],&shrine),Some(("explicit.stat_3653779134".into(),12.0)));
    }
    #[test] fn search_keeps_both_unique_modifiers(){
        let stats=vec![("Skills fire an additional Projectile".into(),"explicit.stat_74338099".into()),("Gain a random Shrine Buff for # seconds when you Blind a\nnon-Blinded Rare or Unique Enemy".into(),"explicit.stat_3653779134".into())];
        let mods=vec!["Skills fire an additional Projectile".into(),"Gain a random Shrine Buff for 15 seconds when you Blind a non-Blinded Rare or Unique Enemy".into()];
        let (url,count)=search_url("poe1","Covens","UNIQUE","The Covetous Dark","Eye Gouger",&mods,&[],&stats).unwrap();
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
    #[test] fn keeps_fixed_numbers_in_trade_stat_text(){
        assert_eq!(template_value("Every 16 seconds you gain Elemental Overload for 8 seconds","Every 16 seconds you gain Elemental Overload for 8 seconds"),Some(0.0));
        assert_eq!(template_value("Every 15 seconds you gain Elemental Overload for 8 seconds","Every 16 seconds you gain Elemental Overload for 8 seconds"),None);
        assert_eq!(template_value("25% chance to Unnerve Enemies for 4 seconds on Hit","#% chance to Unnerve Enemies for 4 seconds on Hit"),Some(20.0));
        assert_eq!(template_value("-7 to Total Mana Cost","# to Total Mana Cost"),Some(-5.6));
        assert_eq!(template_value("+1,234 to maximum Life","+# to maximum Life"),Some(987.2));
    }
    #[test] fn strips_item_metadata_without_losing_group_alignment(){
        let raw="Rarity: RARE\nTest Armour\nCarnal Armour\nEvasion: 333\nEvasionBasePercentile: 0.939\nImplicits: 1\n{enchant}Grants 1% increased Area of Effect per 4% Quality\n{fractured}+35% to Fire Resistance\nCatalyst: Accelerating\nSearing Exarch Item";
        let (_,_,_,mods)=item_details(raw).unwrap();
        assert_eq!(mods.len(),2);
        assert_eq!(item_mod_groups(raw),["enchant","fractured"]);
    }
    #[test] fn repoe_alias_links_local_wording_to_trade_stat(){
        let aliases:Vec<(String,String)>=serde_json::from_str(include_str!("trade_stat_aliases_poe1.json")).unwrap();
        assert!(aliases.iter().any(|(text,id)|text=="#% increased Evasion and Energy Shield"&&id=="explicit.stat_1999113824"));
        assert_eq!(matching_stats("135% increased Evasion and Energy Shield",&aliases).iter().find(|(id,_)|id=="explicit.stat_1999113824"),Some(&(String::from("explicit.stat_1999113824"),108.0)));
    }
    #[test] fn selects_crafted_conversion_from_pob_prefix(){
        let stats=vec![
            ("#% of Physical Damage Converted to Fire Damage".into(),"explicit.stat_1533563525".into()),
            ("#% of Physical Damage Converted to Fire Damage".into(),"crafted.stat_1533563525".into()),
        ];
        let item=json!({"mods":[" {crafted}25% of Physical Damage Converted to Fire Damage"]});
        let (filters,unmatched)=selected_filters(&item,&[0],&stats);
        assert!(unmatched.is_empty());
        assert_eq!(filters[0]["id"],"crafted.stat_1533563525");
        assert_eq!(filters[0]["value"]["min"],20.0);
    }
    #[test] fn selected_modifiers_can_include_a_fifth_crafted_stat(){
        let stats=vec![
            ("#% increased Elemental Damage".into(),"implicit.stat_1".into()),
            ("+#% to Fire Damage over Time Multiplier".into(),"explicit.stat_2".into()),
            ("+# to Level of all Cold Spell Skill Gems".into(),"explicit.stat_3".into()),
            ("#% of Physical Attack Damage Leeched as Mana".into(),"explicit.stat_4".into()),
            ("#% chance to Ignite".into(),"crafted.stat_1335054179".into()),
        ];
        let item=json!({"mods":["30% increased Elemental Damage","+37% to Fire Damage over Time Multiplier","+1 to Level of all Cold Spell Skill Gems","3.01% of Physical Attack Damage Leeched as Mana","{crafted}20% chance to Ignite"],"mod_groups":["implicit","explicit","explicit","explicit","crafted"]});
        let (filters,unmatched)=selected_filters(&item,&[0,1,2,3,4],&stats);
        assert!(unmatched.is_empty());assert_eq!(filters.len(),5);assert_eq!(filters[4]["id"],"crafted.stat_1335054179");assert_eq!(filters[4]["value"]["min"],16.0);
    }
    #[test] fn matches_crafted_fire_and_chaos_resistance(){
        let stats=vec![
            ("+#% to Fire and Chaos Resistances".into(),"explicit.stat_378817135".into()),
            ("+#% to Fire and Chaos Resistances".into(),"crafted.stat_378817135".into()),
        ];
        let item=json!({"mods":["{crafted}+15% to Fire and Chaos Resistances"],"mod_groups":["crafted"]});
        let (filters,unmatched)=selected_filters(&item,&[0],&stats);
        assert!(unmatched.is_empty());assert_eq!(filters[0]["id"],"crafted.stat_378817135");assert_eq!(filters[0]["value"]["min"],12.0);
    }
    #[test] fn reported_crafted_wand_lines_share_one_trade_filter(){
        let stats=vec![
            ("Trigger a Socketed Spell when you Use a Skill, with a 8 second Cooldown".into(),"crafted.stat_3079007202".into()),
            ("Spells Triggered this way have 150% more Cost".into(),"crafted.stat_3079007202".into()),
        ];
        let item=json!({"mods":["{crafted}Trigger a Socketed Spell when you Use a Skill, with a 8 second Cooldown","{crafted}Spells Triggered this way have 150% more Cost"],"mod_groups":["crafted","crafted"]});
        let (filters,unmatched)=selected_filters(&item,&[0,1],&stats);
        assert!(unmatched.is_empty());
        assert_eq!(filters.len(),1);
        assert_eq!(filters[0]["id"],"crafted.stat_3079007202");
        assert!(filters[0].get("value").is_none());
    }
    #[test] fn reported_crafted_flask_rarity_uses_current_trade_wording(){
        let stats=vec![("#% increased Rarity of Items found during Effect".into(),"crafted.stat_3251705960".into())];
        let item=json!({"mods":["{crafted}30% increased Rarity of Items found during Effect"],"mod_groups":["crafted"]});
        let (filters,unmatched)=selected_filters(&item,&[0],&stats);
        assert!(unmatched.is_empty());
        assert_eq!(filters[0]["id"],"crafted.stat_3251705960");
        assert_eq!(filters[0]["value"]["min"],24.0);
    }
    #[test] #[ignore = "calls the live PoE trade stats API"] fn live_reported_modifiers_are_supported(){
        let stats=trade_stats("poe1");
        assert!(!stats.is_empty());
        let wand=json!({"game":"poe1","base":"Opal Wand","mods":["{crafted}Trigger a Socketed Spell when you Use a Skill, with a 8 second Cooldown","{crafted}Spells Triggered this way have 150% more Cost"],"mod_groups":["crafted","crafted"]});
        let flask=json!({"game":"poe1","base":"Silver Flask","mods":["{crafted}30% increased Rarity of Items found during Effect"],"mod_groups":["crafted"]});
        assert!(unmatched_modifiers(&wand).is_empty());
        assert!(unmatched_modifiers(&flask).is_empty());
        let (wand_filters,wand_unmatched)=selected_filters(&wand,&[0,1],&stats);
        assert!(wand_unmatched.is_empty());
        assert_eq!(wand_filters.len(),1);
    }
    #[test] fn imports_core_stats_and_item_art(){
        let raw="Rarity: UNIQUE\nHeadhunter\nLeather Belt\nArmour: 123\nQuality: 20\nImplicits: 1\n+40 to maximum Life\n15% increased Strength";
        assert_eq!(item_core_stats(raw),["Armour: 123","Quality: 20"]);
        assert_eq!(item_icon("poe1","Headhunter","Leather Belt"),Some("https://web.poecdn.com/image/Art/2DItems/Belts/Headhunter.png?scale=1".into()));
        assert!(item_icon("poe2","Headhunter","Leather Belt").is_none());
    }
    #[test] fn base_search_drops_unique_name_and_modifiers(){
        let item=json!({"game":"poe1","league":"Standard","title":"Headhunter","base":"Leather Belt"});
        let url=base_url(&item).unwrap();
        let code=url.rsplit('/').next().unwrap();let bytes=URL_SAFE_NO_PAD.decode(code).unwrap();let mut decoder=GzDecoder::new(bytes.as_slice());let mut query=String::new();decoder.read_to_string(&mut query).unwrap();
        let query:Value=serde_json::from_str(&query).unwrap();
        assert_eq!(query["type"],"Leather Belt");assert!(query.get("name").is_none());assert!(query["stats"][0]["filters"].as_array().unwrap().is_empty());
    }
    #[test] fn separates_nearby_stat_and_joins_wrapped_strength_stat(){
        let raw="Rarity: UNIQUE\nTest Item\nTest Shield\nGain Accuracy Rating equal to your Strength\nnearby Enemies have -12% to Chaos Resistance\nStrength's Damage Bonus instead grants 3% increased Melee\nPhysical Damage per 10 Strength";
        let (_,_,_,mods)=item_details(raw).unwrap();
        assert_eq!(mods,["Gain Accuracy Rating equal to your Strength","nearby Enemies have -12% to Chaos Resistance","Strength's Damage Bonus instead grants 3% increased Melee Physical Damage per 10 Strength"]);
        assert_eq!(item_mod_groups(raw),["explicit","explicit","explicit"]);
        assert_eq!(clean_mods(["Gain Accuracy Rating equal to your Strength nearby Enemies have -12% to Chaos Resistance"]),mods[..2]);
    }
    #[test] fn saved_item_cleanup_keeps_unaffected_selections(){
        let mut item=json!({"game":"poe1","base":"Titanium Spirit Shield","title":"Test Shield","mods":["Armour: 300","+4% chance to block","Gain Accuracy Rating equal to your Strength nearby Enemies have -12% to Chaos Resistance"],"mod_groups":["explicit","implicit","explicit"],"selected_mods":[1],"reviewed":true});
        normalize_item_mods(&mut item);
        assert_eq!(item["mods"],json!(["+4% chance to block","Gain Accuracy Rating equal to your Strength","nearby Enemies have -12% to Chaos Resistance"]));
        assert_eq!(item["mod_groups"],json!(["implicit","explicit","explicit"]));
        assert_eq!(item["selected_mods"],json!([0]));
        assert_eq!(item["reviewed"],true);
    }
    #[test] fn matches_renamed_and_signed_trade_modifiers(){
        let stats=vec![
            ("+#% Chance to Block (Shields)".into(),"explicit.stat_4253454700".into()),
            ("Gain Accuracy Rating equal to your Strength".into(),"explicit.stat_1575519214".into()),
            ("Enemies within 6 metres have +#% to Chaos Resistance".into(),"explicit.stat_1902595112".into()),
            ("Strength's Damage Bonus instead grants 3% increased Melee Physical Damage per 10 Strength".into(),"explicit.stat_1531241759".into()),
            ("Grants Level # Aspect of the Crab".into(),"explicit.effect_3385179923".into()),
            ("#% increased Movement Speed".into(),"explicit.stat_2250533757".into()),
            ("#% increased Duration".into(),"explicit.stat_1256719186".into()),
            ("#% more Duration".into(),"explicit.stat_1506355899".into()),
        ];
        let shield=json!({"base":"Titanium Spirit Shield","mods":["+4% chance to block","Gain Accuracy Rating equal to your Strength","nearby Enemies have -12% to Chaos Resistance","Strength's Damage Bonus instead grants 3% increased Melee Physical Damage per 10 Strength","Grants Level 30 Aspect of the Crab Skill"]});
        let (filters,unmatched)=selected_filters(&shield,&[0,1,2,3,4],&stats);
        assert!(unmatched.is_empty());
        assert_eq!(filters.iter().map(|filter|filter["id"].as_str().unwrap()).collect::<Vec<_>>(),["explicit.stat_4253454700","explicit.stat_1575519214","explicit.stat_1902595112","explicit.stat_1531241759","explicit.effect_3385179923"]);
        assert_eq!(filters[0]["value"]["min"],3.2);
        assert_eq!(filters[2]["value"]["max"],-9.6);
        assert_eq!(filters[4]["value"]["min"],24.0);
        let wrong_base=json!({"base":"Leather Belt","mods":["+4% chance to block"]});
        assert_eq!(selected_filters(&wrong_base,&[0],&stats).1,[0]);
        let flask=json!({"base":"Granite Flask","mods":["10% reduced Movement Speed","25% reduced Duration","34% reduced Duration","48% less Duration"]});
        let (filters,unmatched)=selected_filters(&flask,&[0,1,2,3],&stats);
        assert_eq!(unmatched,[2]);
        assert_eq!(filters[0]["id"],"explicit.stat_2250533757");assert_eq!(filters[0]["value"]["max"],-8.0);
        assert_eq!(filters[1]["id"],"explicit.stat_1256719186");assert_eq!(filters[1]["value"]["max"],-20.0);
        assert_eq!(filters[2]["id"],"explicit.stat_1506355899");assert_eq!(filters[2]["value"]["max"],-38.4);
        assert_eq!(matching_stats_for_base("34% reduced Duration",&stats,Some("Granite Flask"))[0].1,-27.2);
    }
}
