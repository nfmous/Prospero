use std::{collections::{HashMap,HashSet},io::Read,sync::OnceLock,time::Duration};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
use flate2::read::GzDecoder;
use serde_json::Value;

#[derive(Clone,Debug)]
pub struct Generated {pub text:String,pub used:usize,pub omitted:usize}

#[derive(serde::Deserialize)]
struct MapToken {id:i64,trade:String,regex:String}
#[derive(serde::Deserialize)]
struct MapOptimization {ids:Vec<i64>,regex:String}
#[derive(serde::Deserialize)]
struct MapCatalog {tokens:Vec<MapToken>,optimizations:Vec<MapOptimization>}

fn map_catalog()->&'static MapCatalog {
    static CATALOG:OnceLock<MapCatalog>=OnceLock::new();
    CATALOG.get_or_init(||serde_json::from_str(include_str!("poe_re_map_data.json")).expect("bundled poe.re map regex data"))
}

fn map_patterns(trade_id:&str)->Vec<String>{
    let mut patterns:Vec<String>=map_catalog().tokens.iter().filter(|token|token.trade==trade_id).map(|token|token.regex.clone()).collect();
    patterns.sort();patterns.dedup();patterns
}

fn optimized_exclusions(trade_ids:&[String])->(Vec<String>,usize){
    let catalog=map_catalog();
    let mut selected=HashSet::new();
    let mut omitted=0;
    for trade_id in trade_ids {
        let matches:Vec<_>=catalog.tokens.iter().filter(|token|token.trade.as_str()==trade_id.as_str()).collect();
        if matches.is_empty(){omitted+=1;}
        for token in matches {selected.insert(token.id);}
    }
    let mut groups:Vec<_>=catalog.optimizations.iter().filter(|group|group.ids.len()>1).collect();
    groups.sort_by(|a,b|b.ids.len().cmp(&a.ids.len()).then(a.regex.len().cmp(&b.regex.len())));
    let mut patterns=Vec::new();
    for group in groups {
        if group.ids.iter().all(|id|selected.contains(id)) {
            for id in &group.ids {selected.remove(id);}
            patterns.push(group.regex.clone());
        }
    }
    for token in &catalog.tokens {if selected.contains(&token.id){patterns.push(token.regex.clone());}}
    patterns.sort();patterns.dedup();
    (patterns,omitted)
}

pub fn from_url(url:&str)->Result<Generated,String>{
    let url=reqwest::Url::parse(url).map_err(|_|"Invalid trade search URL")?;
    if url.host_str()!=Some("www.pathofexile.com"){return Err("Open an official PoE trade search first".into())}
    let segments:Vec<_>=url.path_segments().ok_or("Invalid trade search path")?.collect();
    let (game,league,code)=match segments.as_slice(){["trade","search",league,code]=> ("poe1",*league,*code),["trade2","search",league,code]=> ("poe2",*league,*code),_=>return Err("Open a trade search with a saved query first".into())};
    let query=if code.starts_with("H4sI"){
        decode_code(code)?
    }else{
        if code.len()>100||!code.bytes().all(|byte|byte.is_ascii_alphanumeric()||byte==b'-'||byte==b'_'){return Err("Invalid trade search code".into())}
        let endpoint=format!("https://www.pathofexile.com/api/{}/search/{league}/{code}",if game=="poe2"{"trade2"}else{"trade"});
        let client=reqwest::blocking::Client::builder().user_agent("Prospero/0.6 (trade regex)").timeout(Duration::from_secs(10)).build().map_err(|_|"Could not prepare trade query request")?;
        client.get(endpoint).send().and_then(|response|response.error_for_status()).and_then(|response|response.json::<Value>()).map_err(|_|"Could not load this trade search query")?
    };
    let query=query.get("query").unwrap_or(&query);
    let stat_texts:HashMap<String,String>=crate::shopping::trade_stats(game).into_iter().map(|(text,id)|(id,text)).collect();
    Ok(generate_for_game(query,&stat_texts,game))
}

fn decode_code(code:&str)->Result<Value,String>{
    let bytes=URL_SAFE_NO_PAD.decode(code.trim_end_matches('=')).map_err(|_|"Could not decode trade search")?;
    let mut body=String::new();GzDecoder::new(bytes.as_slice()).take(131_073).read_to_string(&mut body).map_err(|_|"Could not read trade search")?;
    if body.len()>131_072{return Err("Trade search is too large".into())}
    serde_json::from_str::<Value>(&body).map_err(|_|"Could not parse trade search".into())
}

fn at_least(value:&Value)->Option<String>{
    if value.get("max").is_some_and(|max|!max.is_null()){return None}
    let min=value.get("min")?.as_f64()?;
    if !min.is_finite()||min<0.0||min>999.0{return None}
    let min=min.ceil() as u32;
    let tail=if min<10 {format!("[{min}-9]|[1-9].|\\d..")}
        else if min<100 {let tens=min/10;let ones=min%10;if ones==0&&tens==9{"9.|\\d..".into()}else if ones==0{format!("[{tens}-9].|\\d..")}else if tens==9{format!("9[{ones}-9]|\\d..")}else{format!("{tens}[{ones}-9]|[{}-9].|\\d..",tens+1)}}
        else if min==100{"\\d..".into()}
        else {let hundreds=min/100;let rem=min%100;let higher=if hundreds<9{format!("|[{}-9]..",hundreds+1)}else{String::new()};if rem==0{format!("[{hundreds}-9]..")}else{let two=at_least(&serde_json::json!({"min":rem}))?;let two=two.trim_start_matches('(').trim_end_matches(')').replace("|\\d..","");format!("{hundreds}({two}){higher}")}};
    Some(format!("({tail})"))
}

fn filter_pattern(value:&Value,prefix:&str,suffix:&str)->Option<String>{
    let number=at_least(value)?;
    Some(format!("\"{prefix}.*{number}{suffix}\""))
}

fn map_tier_pattern(value:&Value)->Option<String>{
    if value.get("max").is_none_or(Value::is_null){
        let min=value.get("min")?.as_f64()?;
        if min.is_finite()&&(16.0..=19.0).contains(&min){
            let digit=min.ceil() as u32-10;
            return Some(if digit==9{"\"tier: 19\"".into()}else{format!("\"tier: 1[{digit}-9]\"")})
        }
    }
    filter_pattern(value,"tier:","")
}

// Map types use short terms that stay distinct from ordinary map modifiers.
fn stat_token(id:&str,text:&str,stats:&HashMap<String,String>)->Option<String>{
    match id{
        "implicit.stat_1792283443|1"=>Some("the shaper".into()),
        "implicit.stat_1792283443|2"=>Some("the elder".into()),
        "implicit.stat_2563183002|1"|"implicit.stat_2563183002|2"|"implicit.stat_2563183002|3"|"implicit.stat_2563183002|4"=>Some("citadel".into()),
        "implicit.stat_2696470877"=>Some("originator".into()),
        _=>printable_stat(id,text,stats),
    }
}

fn printable_stat(id:&str,text:&str,stats:&HashMap<String,String>)->Option<String>{
    if text.contains('\n')||text.contains('"'){return None}
    let text=text.trim();if text.len()<6{return None}
    let words:Vec<&str>=text.split_whitespace().collect();
    let mut shortest:Option<&str>=None;
    const GENERIC:&[&str]=&["area","is","are","contains","monsters","monster","rare","cannot","can","be","from","by","the","of","in","to","and","with","for","on","a","an"];
    for start in 0..words.len(){
        for end in start+1..=words.len(){
            if !words[start..end].iter().any(|word|!GENERIC.contains(&word.to_ascii_lowercase().as_str())){continue}
            let fragment=words[start..end].join(" ");
            if fragment.len()<5||fragment.contains('#')||shortest.is_some_and(|best|fragment.len()>=best.len()){continue}
            let Some(offset)=text.find(&fragment) else{continue};
            let Some(found)=text.get(offset..offset+fragment.len()) else{continue};
            if stats.iter().all(|(other_id,other)|other_id==id||!other.to_ascii_lowercase().contains(&found.to_ascii_lowercase())){
                shortest=Some(found);
            }
        }
    }
    shortest.map(regex_escape)
}

fn regex_escape(text:&str)->String{
    let mut result=String::new();for ch in text.chars(){if "\\.^$|?*+()[]{}".contains(ch){result.push('\\')}result.push(ch)}result
}

fn generate(query:&Value,stats:&HashMap<String,String>)->Generated{generate_for_game(query,stats,"poe1")}

fn generate_for_game(query:&Value,stats:&HashMap<String,String>,game:&str)->Generated{
    let mut candidates:Vec<Option<String>>=Vec::new();
    let mut excluded:Vec<String>=Vec::new();
    let mut excluded_mod_ids:Vec<String>=Vec::new();
    let mut counted:Vec<Option<String>>=Vec::new();
    let map=&query["filters"]["map_filters"]["filters"];
    for (key,prefix,suffix) in [("map_iir","m rar","%"),("map_iiq",if game=="poe1"{"as d"}else{"m quant"},"%"),("map_packsize",if game=="poe1"{"r pa"}else{"ck size:"},"%")]{
        if let Some(value)=map.get(key){candidates.push(filter_pattern(value,prefix,suffix))}
    }
    if game=="poe1" {
        for (key,pattern) in [("map_blighted","25% value"),("map_uberblighted","50% value")] {
            match map[key]["option"].as_str(){
                Some("true")=>candidates.push(Some(format!("\"{pattern}\""))),
                Some("false")=>excluded.push(pattern.into()),
                _=>{},
            }
        }
    }
    // poe.re keeps map tier on the trade query, not in the in-game map regex.
    if game!="poe1" {if let Some(value)=map.get("map_tier"){candidates.push(map_tier_pattern(value))}}
    let misc=&query["filters"]["misc_filters"]["filters"];
    if let Some(value)=misc.get("ilvl"){candidates.push(filter_pattern(value,"item level:",""))}
    match misc["corrupted"]["option"].as_str(){
        Some("false")=>candidates.push(Some("!corrupted".into())),
        Some("true")=>candidates.push(Some("corrupted".into())),
        _=>{},
    }
    if let Some(value)=map.get("area_level"){candidates.push(filter_pattern(value,"monster level:",""))}
    for group in query["stats"].as_array().into_iter().flatten().filter(|group|group["type"]=="and"){
        for filter in group["filters"].as_array().into_iter().flatten().filter(|filter|filter["disabled"]!=true){
            match filter["id"].as_str(){
                Some("pseudo.pseudo_map_more_currency_drops")=>candidates.push(filter_pattern(&filter["value"],"cy:","%")),
                Some("pseudo.pseudo_map_more_map_drops"|"pseudo.pseudo_map_more_maps_drops")=>candidates.push(filter_pattern(&filter["value"],if game=="poe1"{"re maps"}else{"maps:"},"%")),
                Some("pseudo.pseudo_map_more_scarab_drops")=>candidates.push(filter_pattern(&filter["value"],"e thr","%")),
                Some("pseudo.pseudo_map_more_card_drops")=>candidates.push(filter_pattern(&filter["value"],"e div","%")),
                _=>{},
            }
        }
    }
    if let Some(rarity)=query["filters"]["type_filters"]["filters"]["rarity"]["option"].as_str(){
        let term=match rarity{"rare"|"magic"|"normal"|"unique" if game=="poe1"=>Some(format!("\"y: {}\"",&rarity[..1])),"rare"|"magic"|"normal"|"unique"=>Some(format!("\"rarity: {rarity}\"")),"nonunique" if game!="poe1"=>Some("\"!y: u\"".into()),_=>None};
        candidates.push(term);
    }
    for group in query["stats"].as_array().into_iter().flatten(){
        let kind=group["type"].as_str().unwrap_or("");
        if kind=="count"{
            if group["value"]["min"].as_u64()==Some(1)&&group["value"]["max"].is_null(){
                let parts:Vec<_>=group["filters"].as_array().into_iter().flatten().filter(|filter|filter["disabled"]!=true)
                    .filter_map(|filter|{let id=filter["id"].as_str()?;if game=="poe1"{let patterns=map_patterns(id);if !patterns.is_empty(){return Some(patterns.join("|"))}}stat_token(id,stats.get(id)?,stats)}).collect();
                counted.push(if parts.is_empty(){None}else{Some(format!("\"{}\"",parts.join("|")))});
            }else{counted.push(None)}
            continue;
        }
        for filter in group["filters"].as_array().into_iter().flatten().filter(|filter|filter["disabled"]!=true){
            let Some(id)=filter["id"].as_str() else{candidates.push(None);continue};
            if kind=="and"&&matches!(id,"pseudo.pseudo_map_more_currency_drops"|"pseudo.pseudo_map_more_map_drops"|"pseudo.pseudo_map_more_maps_drops"|"pseudo.pseudo_map_more_scarab_drops"|"pseudo.pseudo_map_more_card_drops"){continue}
            if game=="poe1"&&kind=="not"&&id.starts_with("explicit."){excluded_mod_ids.push(id.to_owned());continue}
            if game=="poe1"&&kind=="and"&&id.starts_with("explicit."){
                let patterns=map_patterns(id);
                candidates.push(if patterns.is_empty(){None}else{Some(format!("\"{}\"",patterns.join("|")))});
                continue;
            }
            let term=if matches!(kind,"and"|"not")&&filter.get("value").is_none(){stats.get(id).and_then(|text|stat_token(id,text,stats)).map(|pattern|format!("\"{pattern}\""))}
                else{None};
            if kind=="not"{if let Some(pattern)=term{let pattern=pattern.trim_matches('"').to_string();if !excluded.contains(&pattern){excluded.push(pattern)}}else{candidates.push(None)}}else{candidates.push(term)}
        }
    }
    candidates.extend(counted);
    let (mod_exclusions,unknown_mods)=if game=="poe1"{optimized_exclusions(&excluded_mod_ids)}else{(Vec::new(),0)};
    excluded.extend(mod_exclusions);
    let mut output=String::new();let mut used=0;let mut omitted=unknown_mods;
    for (filters,recognized) in [
        (map,&["map_iir","map_iiq","map_packsize","map_tier","area_level","map_blighted","map_uberblighted"][..]),
        (misc,&["ilvl","corrupted"][..]),
        (&query["filters"]["type_filters"]["filters"],&["rarity"][..]),
        (&query["filters"]["trade_filters"]["filters"],&[][..]),
    ]{
        if let Some(entries)=filters.as_object(){for (key,value) in entries{if !recognized.contains(&key.as_str())&&value.as_object().is_some_and(|fields|fields.values().any(|field|!field.is_null())){omitted+=1}}}
    }
    for candidate in candidates{if let Some(candidate)=candidate{if output.len()+candidate.len()+usize::from(!output.is_empty())<=250{if !output.is_empty(){output.push(' ')}output.push_str(&candidate);used+=1}else{omitted+=1}}else{omitted+=1}}
    let mut included=Vec::new();
    for pattern in excluded{
        let length=output.len()+usize::from(!output.is_empty())+3+included.iter().map(String::len).sum::<usize>()+included.len()+pattern.len();
        if length<=250{included.push(pattern);used+=1}else{omitted+=1}
    }
    if !included.is_empty(){if !output.is_empty(){output.push(' ')}output.push_str(&format!("\"!{}\"",included.join("|")))}
    Generated{text:output,used,omitted}
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn map_thresholds_match_example(){
        let query=serde_json::json!({"filters":{"map_filters":{"filters":{"map_tier":{"min":16},"map_iir":{"min":50}}},"type_filters":{"filters":{"rarity":{"option":"nonunique"}}}},"stats":[{"type":"and","filters":[{"id":"pseudo.pseudo_map_more_currency_drops","value":{"min":60}}]}]});
        let result=generate(&query,&HashMap::new());
        assert!(result.text.contains("\"m rar.*([5-9].|\\d..)%\""));
        assert!(!result.text.contains("tier:"));
        assert!(result.text.contains("\"cy:.*([6-9].|\\d..)%\""));
        assert!(!result.text.contains("y: u"));
        assert!(result.text.len()<=250);
    }
    #[test] fn decodes_supplied_map_search(){
        let code="H4sIAAAAAAAACnWQ3WrDMAxG30XXpmRjSza_ygjGc9QhiH8m24UQ9O4lDrTNWK-E9HEO4lshF1tqBr1CTIViAA0ZXWX7PSOIankG_bVCWRKChhALKDjTXJD3gCbQQD7N5KicNsC89p_929B9DAPIKOoG2zD9B6eMdYqnfRhvk_GR0bjKjMEtZuKYMii42Lni9qunALrvREYZH3wrbOzD-icphHzDX3pR7Up0P753IqLau088zhb8ibwcKvM2bWWxZSrHJMRQA_1WhCb2lN0T8TnSbC6Wye7oUdJ4kSudb3RKsQEAAA";
        let query=decode_code(code).unwrap();
        let result=generate(&query,&HashMap::new());
        assert!(result.text.contains("\"m rar.*([5-9].|\\d..)%\""));
        assert!(result.text.contains("\"cy:.*([6-9].|\\d..)%\""));
        assert!(result.omitted>0);
    }
    #[test] fn originator_mod_uses_short_search_term(){
        let stats=HashMap::from([("implicit.stat_2696470877".into(),"Area is Influenced by the Originator's Memories".into())]);
        let query=serde_json::json!({"stats":[{"type":"count","value":{"min":1},"filters":[{"id":"implicit.stat_2696470877"}]}]});
        assert_eq!(generate(&query,&stats).text,"\"originator\"");
        assert!(stats["implicit.stat_2696470877"].to_ascii_lowercase().contains("orig"));
    }
    #[test] fn nonunique_is_trade_only_for_poe1_maps(){
        let query=serde_json::json!({"filters":{"type_filters":{"filters":{"rarity":{"option":"nonunique"}}}}});
        assert_eq!(generate(&query,&HashMap::new()).text,"");
    }
    #[test] fn long_map_mods_fit_with_distinctive_fragments(){
        let ids=["explicit.stat_1140978125","explicit.stat_2931889194","explicit.stat_2073168229"];
        let filters:Vec<_>=ids.iter().map(|id|serde_json::json!({"id":id})).collect();
        let query=serde_json::json!({"filters":{"map_filters":{"filters":{"map_iir":{"min":50},"map_tier":{"min":16}}},"type_filters":{"filters":{"rarity":{"option":"nonunique"}}}},"stats":[{"type":"not","filters":filters}]});
        let result=generate(&query,&HashMap::new());
        assert!(result.text.contains("\"!"));
        assert_eq!(result.omitted,0);
        assert!(result.text.len()<=250);
    }
    #[test] fn groups_exclusions_and_keeps_count_filter(){
        let stats=HashMap::from([
            ("explicit.stat_1140978125".into(),"Monsters cannot be Leeched from".into()),
            ("explicit.stat_3278889477".into(),"Rare Monsters have Physical Thorns reflecting # Physical Damage".into()),
            ("implicit.originator".into(),"Area is Influenced by the Originator's Memories".into()),
        ]);
        let query=serde_json::json!({"stats":[
            {"type":"not","filters":[{"id":"explicit.stat_1140978125"},{"id":"explicit.stat_3278889477"},{"id":"explicit.stat_1140978125"}]},
            {"type":"count","value":{"min":1},"filters":[{"id":"implicit.originator"}]}
        ]});
        let result=generate(&query,&stats);
        assert!(result.text.contains("\"Memories\""));
        assert!(result.text.contains("\"!"));
        assert_eq!(result.omitted,0);
    }
    #[test] fn supplied_map_query_keeps_count_and_exclusions(){
        let code="H4sIAAAAAAAACo2T3W7DIAyF38XX0QSGBMirTFVEE7ohJZARqFZ1vPuUdNqaaUy9QtjnfLb5ucISdUwLtFfwc7TeQQuL6VPQx9FArrb8Au3zFeJlNtCC8xEqONkxmnBL2AFaMO_zaHsbn1ZDh4pRKRVVHHL1p4IqzmrBObKSgqGQUiouRJGBVNSSKU5LCqwRa8KKXTxQg3KihKRYF2sQwWgjEVWximJSIvIygwrSIFMKCeTDqvn_sO20NytEyThnH3cHUdRgSYN1w6hkhGCZc6d5hMMe0PD9yL1P7oGhsVENF0SuN3eo4KzHZNZXPFkHLc13QO2Gv3DzYtLgn25LN-m5m3wwXZ9CMK6_dEPw8wK_yYrkfFgLfvOusHrvtr8y0Zrw01iTqy1q7U9QkK_gcbQvr9EMu9940uOy_cRVkY4m_KfKudrGLvTT62hefLjsrJOeV3zQwcZ9xnmXnH1LX-DJLn0BfPJ27M46WH2z7iGbP-dPevRTGm0EAAA";
        let query=decode_code(code).unwrap();
        let stats:HashMap<String,String>=[
            ("explicit.stat_2931889194","Rare monsters in area are Shaper-Touched"),
            ("explicit.stat_1943574423","Area contains Unstable Tentacle Fiends"),
            ("explicit.stat_3278889477","Rare Monsters have Physical Thorns reflecting # Physical Damage"),
            ("explicit.stat_1217583941","Buffs on Players expire #% faster"),
            ("explicit.stat_25225034","Area contains Drowning Orbs"),
            ("explicit.stat_1140978125","Monsters cannot be Leeched from"),
            ("explicit.stat_2073168229","Area contains Runes of the Searing Exarch"),
            ("explicit.stat_3938822425","Rare Monsters have Elemental Thorns reflecting # Elemental Damage"),
            ("explicit.stat_1706239920","Rare Monsters have #% chance to have a Volatile Core"),
            ("implicit.stat_1792283443|1","Area is influenced by The Shaper"),
            ("implicit.stat_1792283443|2","Area is influenced by The Elder"),
            ("implicit.stat_2563183002|1","Map contains Baran's Citadel"),
            ("implicit.stat_2563183002|2","Map contains Veritania's Citadel"),
            ("implicit.stat_2563183002|3","Map contains Al-Hezmin's Citadel"),
            ("implicit.stat_2563183002|4","Map contains Drox's Citadel"),
            ("implicit.stat_2696470877","Area is Influenced by the Originator's Memories"),
        ].into_iter().map(|(id,text)|(id.into(),text.into())).collect();
        let result=generate(&query,&stats);
        assert!(result.text.contains("\"originator\""),"{}",result.text);
        assert!(result.text.contains("\"!"),"{}",result.text);
        assert!(!result.text.contains("tier:"),"{}",result.text);
        assert!(result.text.len()<=250);
    }
}
