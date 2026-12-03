          let shoppingFolders=[];
          const shoppingParent=value=>value==null?'root':String(value);
          const shoppingOrder=value=>Number.isFinite(value.order)?value.order:Number.MAX_SAFE_INTEGER;
          const shoppingDrop=(event,parent,before=null)=>{
            event.preventDefault();event.stopPropagation();
            event.currentTarget.classList.remove('shop-drop-before','shop-drop-inside');
            let source;try{source=JSON.parse(event.dataTransfer.getData('application/x-prospero-shopping'))}catch{return}
            if(source.game!==shoppingGame)return;
            shoppingAction({action:'move',game:shoppingGame,kind:source.kind,id:source.id,parent,before_kind:before?.kind,before_id:before?.id});
          };
          const shoppingDrag=(event,kind,id)=>{
            event.stopPropagation();
            event.dataTransfer.setData('application/x-prospero-shopping',JSON.stringify({kind,id,game:shoppingGame}));
            event.dataTransfer.effectAllowed='move';
            event.currentTarget.classList.add('shop-row-dragging');
          };
          const shoppingBefore=(element)=>{
            let next=element.nextElementSibling;
            while(next&&!next.dataset.entryKind)next=next.nextElementSibling;
            return next?{kind:next.dataset.entryKind,id:Number(next.dataset.entryId)}:null;
          };
          const shoppingItemCard=item=>{
            const pending=item.reviewed===false;
            const card=document.createElement('div');card.className='shop-card'+(item.acquired?' done':'');
            card.dataset.entryKind='item';card.dataset.entryId=String(item.id);card.draggable=true;
            card.style.cssText='display:flex;align-items:center;gap:8px;min-height:54px;padding:5px 7px;margin:4px 0;cursor:grab;border:1px solid '+(pending?'#a44747':'#414955')+';border-radius:6px;background:'+(pending?'#44252a':'#22262d');
            card.title='Drag to reorder · Click to open · Ctrl+click to search the base';
            card.ondragstart=e=>shoppingDrag(e,'item',item.id);card.ondragend=()=>card.classList.remove('shop-row-dragging');
            card.ondragover=e=>{e.preventDefault();e.stopPropagation();card.classList.add('shop-drop-before')};
            card.ondragleave=()=>card.classList.remove('shop-drop-before');
            card.ondrop=e=>shoppingDrop(e,item.folder_id??null,e.clientY<card.getBoundingClientRect().top+card.offsetHeight/2?{kind:'item',id:item.id}:shoppingBefore(card));
            card.onclick=e=>openShoppingItem(item,e.ctrlKey);card.tabIndex=0;card.onkeydown=e=>{if(e.target===card&&(e.key==='Enter'||e.key===' ')){e.preventDefault();openShoppingItem(item,e.ctrlKey)}};
            const grip=document.createElement('span');grip.textContent='⋮⋮';grip.title='Drag to move';grip.style.cssText='color:#aeb5c0;font-size:16px;cursor:grab';card.appendChild(grip);card.appendChild(shoppingArt(item,38));
            const content=document.createElement('div');content.style.cssText='min-width:0;flex:1';
            const heading=document.createElement('div');heading.style.cssText='display:flex;align-items:center;gap:4px;min-width:0';
            const title=document.createElement('strong');title.textContent=(item.acquired?'✓ ':'')+item.title;title.style.cssText='display:block;min-width:0;font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:'+(shoppingRarityColor(item)||'#eee');heading.appendChild(title);
            if(item.corrupted===true){const badge=document.createElement('span');badge.textContent='[C]';badge.title='Corrupted';badge.style.cssText='flex:none;color:#f17070;font:700 11px Segoe UI,sans-serif';heading.appendChild(badge)}
            const detail=document.createElement('small');detail.textContent=pending?'[Modifiers needed to be selected]':(item.base&&item.base!==item.title?item.base+' · ':'')+(item.slot==='Manual'?'Saved trade search':(item.selected_mods||[]).length+' selected modifiers');detail.style.cssText='display:block;margin:2px 0 0;font-size:10px;color:'+(pending?'#ffb3b3':'#aab1bc')+';overflow:hidden;text-overflow:ellipsis;white-space:nowrap';content.append(heading,detail);card.appendChild(content);
            const actions=document.createElement('div');actions.style.cssText='display:flex;gap:2px;flex:none';const addAction=(symbol,label,action)=>{const button=document.createElement('button');button.textContent=symbol;button.title=label;button.setAttribute('aria-label',label);button.style.cssText='width:27px;height:27px;padding:0;font-size:14px';button.onclick=e=>{e.stopPropagation();action()};actions.appendChild(button)};
            addAction('↗',pending?'Search base':'Open search',()=>shoppingAction({action:pending&&item.base?'base':'open',id:item.id}));
            addAction(item.acquired?'↶':'✓',item.acquired?'Need again':'Acquired',()=>shoppingAction({action:'toggle',id:item.id}));
            addAction('✎','Edit link',()=>{if(content.querySelector('.shop-edit'))return;const editor=document.createElement('div');editor.className='shop-edit';editor.style.cssText='display:flex;gap:4px;margin-top:6px';const input=document.createElement('input');input.type='url';input.value=item.url;input.setAttribute('aria-label','Official trade search URL');const save=document.createElement('button');save.textContent='Save';save.onclick=e=>{e.stopPropagation();shoppingAction({action:'url',id:item.id,url:input.value.trim()});editor.remove()};const cancel=document.createElement('button');cancel.textContent='Cancel';cancel.onclick=e=>{e.stopPropagation();editor.remove()};editor.onclick=e=>e.stopPropagation();editor.append(input,save,cancel);content.appendChild(editor);input.focus();input.select()});
            addAction('×','Remove item',()=>shoppingAction({action:'delete',id:item.id}));card.appendChild(actions);
            return card;
          };
          window.setShopping=(items,game,folders=[])=>{
            shopping=items;shoppingGame=game;shoppingFolders=folders;shoppingList.replaceChildren();
            const visibleItems=items.filter(item=>item.game===game),visibleFolders=folders.filter(folder=>folder.game===game);
            const knownFolders=new Set(visibleFolders.map(folder=>folder.id));
            const destination=document.getElementById('shopping-add-folder'),selected=destination.value;destination.replaceChildren();const top=document.createElement('option');top.value='';top.textContent='Top level';destination.appendChild(top);for(const folder of visibleFolders){const option=document.createElement('option');option.value=String(folder.id);let depth=0,ancestor=folder.parent;while(ancestor!=null&&depth<12){depth++;ancestor=visibleFolders.find(candidate=>candidate.id===ancestor)?.parent??null}option.textContent='  '.repeat(depth)+folder.name;destination.appendChild(option)}destination.value=selected;
            const folderChildren=new Map(),itemChildren=new Map();
            for(const entry of visibleFolders){const key=shoppingParent(knownFolders.has(entry.parent)?entry.parent:null);if(!folderChildren.has(key))folderChildren.set(key,[]);folderChildren.get(key).push(entry)}
            for(const entry of visibleItems){const key=shoppingParent(knownFolders.has(entry.folder_id)?entry.folder_id:null);if(!itemChildren.has(key))itemChildren.set(key,[]);itemChildren.get(key).push(entry)}
            const children=parent=>[...(folderChildren.get(shoppingParent(parent))||[]).map(value=>({kind:'folder',value})),...(itemChildren.get(shoppingParent(parent))||[]).map(value=>({kind:'item',value}))].sort((a,b)=>shoppingOrder(a.value)-shoppingOrder(b.value)||Number(a.value.id)-Number(b.value.id));
            const countItems=(parent,seen=new Set())=>{if(seen.has(parent))return 0;seen.add(parent);let count=(itemChildren.get(shoppingParent(parent))||[]).length;for(const child of folderChildren.get(shoppingParent(parent))||[])count+=countItems(child.id,seen);return count};
            const makeFolder=(entry,depth=0)=>{
              const element=document.createElement('details');element.dataset.entryKind='folder';element.dataset.entryId=String(entry.id);element.draggable=true;element.open=openShoppingFolders.has(game+':'+entry.id);
              element.style.cssText='margin:7px 0;border:1px solid #726758;border-radius:8px;background:linear-gradient(#373a3e,#292d33 35px,#20252b);box-shadow:inset 0 1px 0 #8c827099,0 2px 5px #0007;overflow:hidden';
              element.ondragstart=e=>shoppingDrag(e,'folder',entry.id);element.ondragend=()=>element.classList.remove('shop-row-dragging');
              const summary=document.createElement('summary');summary.style.cssText='display:flex;align-items:center;gap:5px;min-height:38px;padding:6px 8px;cursor:pointer;list-style:none;color:#e8dcc5';
              const grip=document.createElement('span');grip.textContent='⋮⋮';grip.title='Drag to move folder';grip.style.cssText='color:#aeb5c0;cursor:grab';const arrow=document.createElement('span');arrow.textContent=element.open?'▾':'▸';arrow.style.cssText='width:12px;color:#d3b879';const name=document.createElement('strong');name.textContent=entry.name;name.style.cssText='min-width:0;flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:12px';const count=document.createElement('span');count.textContent=countItems(entry.id)+' items';count.style.cssText='font-size:10px;color:#aeb9c6';
              const button=(label,title,action)=>{const control=document.createElement('button');control.textContent=label;control.title=title;control.style.cssText='padding:3px 5px;font-size:10px';control.onclick=e=>{e.preventDefault();e.stopPropagation();action()};return control};
              summary.append(grip,arrow,name,count,
                button('+','New subfolder',async()=>{const name=await appDialog('prompt','New subfolder name');if(name?.trim())shoppingAction({action:'folder-create',game,name:name.trim(),parent:entry.id})}),
                button('✎','Rename folder',async()=>{const name=await appDialog('prompt','Rename folder',entry.name);if(name?.trim())shoppingAction({action:'folder-rename',game,id:entry.id,name:name.trim()})}),
                button('×','Delete folder',async()=>{const mode=await folderDeleteDialog(entry.name);if(mode)shoppingAction({action:'folder-remove',game,id:entry.id,mode})}));
              summary.ondragover=e=>{e.preventDefault();e.stopPropagation();summary.classList.add(e.clientY<summary.getBoundingClientRect().top+10?'shop-drop-before':'shop-drop-inside')};
              summary.ondragleave=()=>summary.classList.remove('shop-drop-before','shop-drop-inside');
              summary.ondrop=e=>shoppingDrop(e,e.clientY<summary.getBoundingClientRect().top+10?entry.parent??null:entry.id,e.clientY<summary.getBoundingClientRect().top+10?{kind:'folder',id:entry.id}:null);
              element.appendChild(summary);element.addEventListener('toggle',()=>{arrow.textContent=element.open?'▾':'▸';const key=game+':'+entry.id;if(element.open)openShoppingFolders.add(key);else openShoppingFolders.delete(key)});
              const body=document.createElement('div');body.style.cssText='padding:4px 7px 7px;border-top:1px solid #514d47;min-height:18px';body.ondragover=e=>{if(e.target===body){e.preventDefault();e.stopPropagation();body.classList.add('shop-drop-inside')}};body.ondragleave=()=>body.classList.remove('shop-drop-inside');body.ondrop=e=>{if(e.target===body)shoppingDrop(e,entry.id)};
              const directItems=itemChildren.get(shoppingParent(entry.id))||[];
              if(directItems.length&&entry.name!=='Manual'){const leagueRow=document.createElement('div');leagueRow.style.cssText='display:flex;gap:4px;margin:2px 0 6px';const leagueInput=document.createElement('input');leagueInput.value=directItems[0].league||'Standard';leagueInput.setAttribute('aria-label',entry.name+' trade league');const apply=document.createElement('button');apply.textContent='Set league';apply.onclick=()=>shoppingAction({action:'league-folder',folder_id:entry.id,game,league:leagueInput.value.trim()});leagueRow.append(leagueInput,apply);body.appendChild(leagueRow)}
              if(depth<30)for(const child of children(entry.id))body.appendChild(child.kind==='folder'?makeFolder(child.value,depth+1):shoppingItemCard(child.value));
              element.appendChild(body);return element;
            };
            for(const child of children(null))shoppingList.appendChild(child.kind==='folder'?makeFolder(child.value):shoppingItemCard(child.value));
            if(!visibleItems.length&&!visibleFolders.length){const empty=document.createElement('div');empty.textContent='No shopping items or folders for '+(game==='poe2'?'PoE2':'PoE1');empty.style.cssText='padding:10px;color:#aeb6c0;font-size:12px';shoppingList.appendChild(empty)}
            const rootDrop=document.createElement('div');rootDrop.id='shopping-root-drop';rootDrop.textContent='Drop here to move an item or folder to the top level';rootDrop.ondragover=e=>{e.preventDefault();rootDrop.classList.add('shop-drop-inside')};rootDrop.ondragleave=()=>rootDrop.classList.remove('shop-drop-inside');rootDrop.ondrop=e=>shoppingDrop(e,null);shoppingList.appendChild(rootDrop);
          };
