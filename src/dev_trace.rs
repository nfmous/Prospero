use std::{fs::{self,OpenOptions},io::{BufWriter,Write},path::PathBuf,sync::mpsc::{self,RecvTimeoutError,Sender},thread,time::Duration};

pub fn start_writer(path:PathBuf)->Option<Sender<String>> {
    if let Some(parent)=path.parent(){fs::create_dir_all(parent).ok()?;}
    let file=OpenOptions::new().create(true).append(true).open(path).ok()?;
    let (sender,receiver)=mpsc::channel::<String>();
    thread::spawn(move||{
        let mut writer=BufWriter::new(file);
        loop {match receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(line)=>{if writer.write_all(line.as_bytes()).and_then(|_|writer.write_all(b"\n")).is_err(){break}},
            Err(RecvTimeoutError::Timeout)=>{if writer.flush().is_err(){break}},
            Err(RecvTimeoutError::Disconnected)=>{let _=writer.flush();break},
        }}
    });
    Some(sender)
}

pub fn script(id:usize)->String {
    const SCRIPT:&str=r#"
    (()=>{
      const id=__SESSION_ID__;
      const emit=(kind,payload)=>{try{window.ipc.postMessage('trace:'+id+':'+JSON.stringify({kind,source:/\/live\/?$/i.test(location.pathname)?'live':'standard',client_utc:new Date().toISOString(),client_ms:Date.now(),page_url:location.href,...payload}))}catch(_){}};
      const selector='.resultset .row, .resultset .result, .results .row, .results .result';
      const seen=new WeakMap();
      const row=(node)=>{
        const item=node.closest?.('.row[data-id]')||node;
        const tradeId=item.getAttribute('data-id')||item.querySelector('[data-id]')?.getAttribute('data-id')||null;
        if(seen.has(item)&&seen.get(item)===tradeId)return;
        seen.set(item,tradeId);
        const price=item.querySelector('[data-field="price"], .price, .price-container, [class*="price"]');
        emit('listing',{trade_id:tradeId,price_text:(price?.innerText||price?.textContent||'').trim().slice(0,300),listing_text:(item.innerText||item.textContent||'').trim().slice(0,1200)});
      };
      const scan=(root)=>{if(root.nodeType!==1)return;if(root.matches?.(selector))row(root);root.querySelectorAll?.(selector).forEach(row)};
      const start=()=>{scan(document.body);new MutationObserver(records=>{for(const record of records){if(record.type==='attributes'){const candidate=record.target.closest?.(selector);if(candidate)row(candidate);else scan(record.target)}else for(const node of record.addedNodes)scan(node)}}).observe(document.body,{childList:true,subtree:true,attributes:true,attributeFilter:['data-id']})};
      if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',start,{once:true});else start();
      const rateHeaders=(get)=>{const result={};for(const name of ['X-Rate-Limit-Ip','X-Rate-Limit-Ip-State','X-Rate-Limit-Account','X-Rate-Limit-Account-State','X-Rate-Limit-Policy','X-Rate-Limit-Rules','Retry-After']){try{const value=get(name);if(value)result[name]=value}catch(_){}}return result};
      const originalFetch=window.fetch;
      if(originalFetch)window.fetch=function(...args){const started=performance.now();const request=args[0];const url=String(request?.url||request);const method=String(args[1]?.method||request?.method||'GET');return originalFetch.apply(this,args).then(response=>{emit('request',{transport:'fetch',method,url,status:response.status,duration_ms:Math.round(performance.now()-started),rate_headers:rateHeaders(name=>response.headers.get(name))});return response},error=>{emit('request',{transport:'fetch',method,url,status:0,error:String(error),duration_ms:Math.round(performance.now()-started)});throw error})};
      const open=XMLHttpRequest.prototype.open,send=XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.open=function(method,url,...rest){this.__prosperoTrace={method:String(method),url:String(url)};return open.call(this,method,url,...rest)};
      XMLHttpRequest.prototype.send=function(...args){const request=this.__prosperoTrace;if(request){const started=performance.now();this.addEventListener('loadend',()=>emit('request',{transport:'xhr',method:request.method,url:request.url,status:this.status,duration_ms:Math.round(performance.now()-started),rate_headers:rateHeaders(name=>this.getResponseHeader(name))}),{once:true})}return send.apply(this,args)};
      for(const name of ['WebSocket','EventSource']){
        const Native=window[name];if(!Native)continue;
        function Traced(...args){const stream=new Native(...args),url=String(args[0]);
          stream.addEventListener('open',()=>emit('stream',{transport:name,url,phase:'open'}));
          stream.addEventListener('error',()=>emit('stream',{transport:name,url,phase:'error'}));
          if(name==='WebSocket')stream.addEventListener('close',event=>emit('stream',{transport:name,url,phase:'close',code:event.code,reason:event.reason}));
          stream.addEventListener('message',event=>emit('stream',{transport:name,url,phase:'message',size:typeof event.data==='string'?event.data.length:event.data?.size||event.data?.byteLength||0}));
          return stream;
        }
        Traced.prototype=Native.prototype;Object.setPrototypeOf(Traced,Native);window[name]=Traced;
      }
    })();
    "#;
    SCRIPT.replace("__SESSION_ID__",&id.to_string())
}
