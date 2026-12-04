use std::{collections::HashMap,io::Read,time::Duration};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
use flate2::read::GzDecoder;
use serde_json::Value;

#[derive(Clone,Debug)]
pub struct Generated {pub text:String,pub used:usize,pub omitted:usize}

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
    Ok(generate(query,&stat_texts))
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
        else if min<100 {let tens=min/10;let ones=min%10;if ones==0{format!("[{tens}-9].|\\d..")}else if tens==9{format!("9[{ones}-9]|\\d..")}else{format!("{tens}[{ones}-9]|[{}-9].|\\d..",tens+1)}}
        else if min==100{"\\d..".into()}
        else {let hundreds=min/100;let rem=min%100;let higher=if hundreds<9{format!("|[{}-9]..",hundreds+1)}else{String::new()};if rem==0{format!("[{hundreds}-9]..")}else{let two=at_least(&serde_json::json!({"min":rem}))?;let two=two.trim_start_matches('(').trim_end_matches(')').replace("|\\d..","");format!("{hundreds}({two}){higher}")}};
    Some(format!("({tail})"))
}

fn filter_pattern(value:&Value,prefix:&str,suffix:&str)->Option<String>{
    let number=at_least(value)?;
    Some(format!("\"{prefix}.*{number}{suffix}\""))
}

fn printable_stat(text:&str)->Option<String>{
    if text.contains('#')||text.contains('\n')||text.contains('"'){return None}
    let text=text.trim();if text.len()<6{return None}
    Some(regex_escape(text))
}

fn regex_escape(text:&str)->String{
    let mut result=String::new();for ch in text.chars(){if "\\.^$|?*+()[]{}".contains(ch){result.push('\\')}result.push(ch)}result
}

fn generate(query:&Value,stats:&HashMap<String,String>)->Generated{
    let mut candidates:Vec<Option<String>>=Vec::new();
    let map=&query["filters"]["map_filters"]["filters"];
    for (key,prefix,suffix) in [("map_iir","m rar","%"),("map_iiq","m quant","%"),("map_packsize","ck size:","%"),("map_tier","map tier:","")]{
        if let Some(value)=map.get(key){candidates.push(filter_pattern(value,prefix,suffix))}
    }
    let misc=&query["filters"]["misc_filters"]["filters"];
    if let Some(value)=misc.get("ilvl"){candidates.push(filter_pattern(value,"item level:",""))}
    if let Some(value)=map.get("area_level"){candidates.push(filter_pattern(value,"area level:",""))}
    for group in query["stats"].as_array().into_iter().flatten().filter(|group|group["type"]=="and"){
        for filter in group["filters"].as_array().into_iter().flatten().filter(|filter|filter["disabled"]!=true){
            match filter["id"].as_str(){
                Some("pseudo.pseudo_map_more_currency_drops")=>candidates.push(filter_pattern(&filter["value"],"cy:","%")),
                Some("pseudo.pseudo_map_more_maps_drops")=>candidates.push(filter_pattern(&filter["value"],"maps:","%")),
                _=>{},
            }
        }
    }
    if let Some(rarity)=query["filters"]["type_filters"]["filters"]["rarity"]["option"].as_str(){
        let term=match rarity{"rare"|"magic"|"normal"|"unique"=>Some(format!("\"rarity: {rarity}\"")),"nonunique"=>Some("!\"rarity: unique\"".into()),_=>None};
        candidates.push(term);
    }
    for group in query["stats"].as_array().into_iter().flatten(){
        let kind=group["type"].as_str().unwrap_or("");
        for filter in group["filters"].as_array().into_iter().flatten().filter(|filter|filter["disabled"]!=true){
            let Some(id)=filter["id"].as_str() else{candidates.push(None);continue};
            if kind=="and"&&matches!(id,"pseudo.pseudo_map_more_currency_drops"|"pseudo.pseudo_map_more_maps_drops"){continue}
            let term=if matches!(kind,"and"|"not")&&filter.get("value").is_none(){stats.get(id).and_then(|text|printable_stat(text)).map(|pattern|format!("{}\"{pattern}\"",if kind=="not"{"!"}else{""}))}
                else{None};
            candidates.push(term);
        }
    }
    let mut output=String::new();let mut used=0;let mut omitted=0;
    for (filters,recognized) in [
        (map,&["map_iir","map_iiq","map_packsize","map_tier","area_level"][..]),
        (misc,&["ilvl"][..]),
        (&query["filters"]["type_filters"]["filters"],&["rarity"][..]),
        (&query["filters"]["trade_filters"]["filters"],&[][..]),
    ]{
        if let Some(entries)=filters.as_object(){for (key,value) in entries{if !recognized.contains(&key.as_str())&&value.as_object().is_some_and(|fields|fields.values().any(|field|!field.is_null())){omitted+=1}}}
    }
    for candidate in candidates{if let Some(candidate)=candidate{if output.len()+candidate.len()+usize::from(!output.is_empty())<=250{if !output.is_empty(){output.push(' ')}output.push_str(&candidate);used+=1}else{omitted+=1}}else{omitted+=1}}
    Generated{text:output,used,omitted}
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn map_thresholds_match_example(){
        let query=serde_json::json!({"filters":{"map_filters":{"filters":{"map_tier":{"min":16},"map_iir":{"min":50}}},"type_filters":{"filters":{"rarity":{"option":"nonunique"}}}},"stats":[{"type":"and","filters":[{"id":"pseudo.pseudo_map_more_currency_drops","value":{"min":60}}]}]});
        let result=generate(&query,&HashMap::new());
        assert!(result.text.contains("\"m rar.*([5-9].|\\d..)%\""));
        assert!(result.text.contains("\"cy:.*([6-9].|\\d..)%\""));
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
}
