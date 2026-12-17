use std::time::Duration;

use serde_json::{json,Value};

fn limit(value:&str,max:usize)->String {value.chars().take(max).collect()}

pub fn payload(item:&Value,index:usize)->Result<Value,String>{
    let game=item["game"].as_str().filter(|game|matches!(*game,"poe1"|"poe2")).ok_or("Missing game")?;
    let modifier=item["mods"].get(index).and_then(Value::as_str).filter(|mod_text|!mod_text.is_empty()).ok_or("Missing modifier")?;
    let group=item["mod_groups"].get(index).and_then(Value::as_str).or_else(||{
        let line=modifier.trim_start();
        if line.starts_with("{crafted}"){Some("crafted")}
        else if line.starts_with("{fractured}"){Some("fractured")}
        else if line.starts_with("{enchant}"){Some("enchant")}
        else{None}
    }).unwrap_or("unknown");
    Ok(json!({
        "app_version":env!("CARGO_PKG_VERSION"),
        "game":game,
        "item_name":limit(item["title"].as_str().unwrap_or(""),120),
        "item_base":limit(item["base"].as_str().unwrap_or(""),120),
        "modifier_group":limit(group,30),
        "modifier_text":limit(modifier,300),
        "selected_count":item["selected_mods"].as_array().map_or(0,Vec::len),
    }))
}

fn endpoint()->Result<reqwest::Url,String>{
    let configured=std::env::var("PROSPERO_MOD_REPORT_URL").ok().or_else(||option_env!("PROSPERO_MOD_REPORT_URL").map(str::to_string)).filter(|url|!url.is_empty()).unwrap_or_else(||"https://prospero-mod-reports.nfmous-prospero.workers.dev/report".to_string());
    let url=reqwest::Url::parse(&configured).map_err(|_|"Invalid report endpoint")?;
    let local=matches!(url.host_str(),Some("localhost"|"127.0.0.1"));
    if !((url.scheme()=="https")||(local&&url.scheme()=="http"))||url.username()!=""||url.password().is_some()||url.fragment().is_some(){return Err("Invalid report endpoint".into())}
    Ok(url)
}

pub fn send(item:&Value,index:usize)->Result<(),String>{
    let body=payload(item,index)?;
    send_body(&body)
}

#[cfg(debug_assertions)]
pub fn price_payload(item:&Value,index:usize)->Result<Value,String>{
    let mut body=payload(item,index)?;
    let modifier=body["modifier_text"].as_str().ok_or("Missing modifier")?;
    body["modifier_text"]=json!(format!("[in-dev] {}",limit(modifier,291)));
    Ok(body)
}

#[cfg(debug_assertions)]
pub fn send_price(item:&Value,index:usize)->Result<(),String>{
    send_body(&price_payload(item,index)?)
}

pub fn feedback_payload(message:&str,game:&str)->Result<Value,String>{
    let message=message.trim();
    if message.is_empty()||message.chars().count()>512{return Err("Enter a report of up to 512 characters".into())}
    if !matches!(game,"poe1"|"poe2"){return Err("Missing game".into())}
    Ok(json!({"kind":"feedback","app_version":env!("CARGO_PKG_VERSION"),"game":game,"message":message}))
}

pub fn send_feedback(message:&str,game:&str)->Result<(),String>{
    send_body(&feedback_payload(message,game)?)
}

fn send_body(body:&Value)->Result<(),String>{
    let url=endpoint()?;
    let client=reqwest::blocking::Client::builder().user_agent("Prospero report").redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(10)).build().map_err(|_|"Could not prepare report")?;
    let response=client.post(url).json(body).send().map_err(|_|"Could not reach the report collector")?;
    if !response.status().is_success(){return Err(format!("Report collector returned {}",response.status()))}
    Ok(())
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn report_includes_only_modifier_context(){
        let item=json!({"game":"poe1","title":"Test Sceptre","base":"Abyssal Sceptre","mods":["{crafted}20% chance to Ignite"],"mod_groups":["crafted"],"selected_mods":[0],"account":"private account","url":"private url"});
        let report=payload(&item,0).unwrap();
        assert_eq!(report["modifier_text"],"{crafted}20% chance to Ignite");
        assert_eq!(report["modifier_group"],"crafted");
        assert_eq!(report["item_base"],"Abyssal Sceptre");
        assert!(report.get("account").is_none()&&report.get("url").is_none());
        assert!(payload(&item,1).is_err());
    }
    #[test] fn feedback_is_bounded_and_contains_no_activity(){
        let report=feedback_payload(&"a".repeat(512),"poe2").unwrap();
        assert_eq!(report["message"].as_str().unwrap().chars().count(),512);
        assert_eq!(report["kind"],"feedback");
        assert!(report.get("item_name").is_none());
        assert!(feedback_payload(&"a".repeat(513),"poe2").is_err());
        assert!(feedback_payload("   ","poe1").is_err());
    }
    #[cfg(debug_assertions)]
    #[test] fn price_report_marks_its_source(){
        let item=json!({"game":"poe1","title":"Diamond Flask","base":"Diamond Flask","mods":["40% increased Critical Strike Multiplier during Effect"],"mod_groups":["explicit"],"selected_mods":[0]});
        let report=price_payload(&item,0).unwrap();
        assert_eq!(report["modifier_text"],"[in-dev] 40% increased Critical Strike Multiplier during Effect");
        assert_eq!(report["modifier_group"],"explicit");
        assert_eq!(report["selected_count"],1);
    }
}
