(() => {
  const el = id => document.getElementById('macro-' + id);
  const view = document.getElementById('macros-view');
  const toggle = document.getElementById('macros-button');
  const menu = el('category-menu'), price = el('price');
  let menuIndex = null;
  const post = (kind, value) => window.ipc.postMessage(kind + ':0:' + value);
  let state, recording, pending, busy = false;
  const change = (action, fields = {}) => {
    if (busy) return;
    if (fields.name?.length > 50) return status('Use at most 50 characters for a category.');
    if (fields.message?.length > 1024) return status('Use at most 1024 characters per macro.');
    busy = true;
    post('macro', JSON.stringify({action, ...fields}));
  };
  const button = (label, action, style, title) => {
    const node = document.createElement('button');
    node.textContent = label;
    node.onclick = action;
    if (style) node.className = style;
    if (title) node.title = title;
    return node;
  };
  const status = message => el('status').textContent = message || '';
  window.chatMacroStatus = status;

  function stopRecording() {
    if (!recording) return;
    recording.button.textContent = recording.label;
    recording = pending = null;
    post('macro-record', '0');
    status('');
  }
  function record(node, index) {
    if (recording?.button === node) return stopRecording();
    stopRecording();
    recording = {button:node, index, label:node.textContent};
    post('macro-record', '1');
    node.focus();
    node.textContent = 'Press keys…';
    node.onblur = stopRecording;
    status('Press F1–F11 or Ctrl, Alt or Shift with a letter, digit or F key. Backspace clears. Esc cancels.');
  }
  window.macroConflict = () => {
    if (!recording) return;
    pending = null;
    status('That shortcut is already in use. Try another or press Esc to cancel.');
  };
  document.addEventListener('keydown', event => {
    if (view.hidden) return;
    if (event.key === 'Escape' && !menu.hidden) {
      event.preventDefault();
      closeMenu();
      el('customize').focus();
      return;
    }
    if (event.target === price && (event.key === 'Enter' || event.key === 'Escape')) {
      event.preventDefault();
      price.blur();
      return;
    }
    if (recording) {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.repeat) return;
      const code = event.code;
      if (code === 'Escape') return stopRecording();
      if (code === 'Backspace' || code === 'Delete') {
        pending = {code, hotkey:null};
        return;
      }
      if (/^(Control|Alt|Shift)(Left|Right)$/.test(code)) return;
      const fn = /^F([1-9]|1[0-2])$/.test(code);
      const key = fn ? code : /^Key[A-Z]$/.test(code) ? code.slice(3) : /^Digit[0-9]$/.test(code) ? code.slice(5) : null;
      if (!key || event.metaKey || !(fn || event.ctrlKey || event.shiftKey || event.altKey)) {
        pending = null;
        return status('Choose a function key or use Ctrl, Shift or Alt with a letter or digit.');
      }
      const hotkey = [event.ctrlKey && 'Ctrl',event.shiftKey && 'Shift',event.altKey && 'Alt',key].filter(Boolean).join('+');
      pending = {code,hotkey};
      recording.button.textContent = hotkey;
    } else if (event.key === 'Escape' && shellPopupLayers.size === 1) {
      event.preventDefault();
      open(false);
    } else if (event.repeat && event.key === 'Enter' && view.contains(event.target)) {
      event.preventDefault();
    }
  }, true);
  // Commit on release so the recorded press cannot run its own new binding.
  document.addEventListener('keyup', event => {
    if (!recording || pending?.code !== event.code) return;
    event.preventDefault();
    const index = recording.index, hotkey = pending.hotkey;
    stopRecording();
    change('bind', {index,hotkey});
  }, true);
  window.addEventListener('blur', stopRecording);

  function open(show) {
    stopRecording();
    closeMenu();
    view.hidden = !show;
    for (const id of ['panel','divider','sign-in-chrome']) document.getElementById(id).inert = show;
    toggle.setAttribute('aria-expanded',String(show));
    setShellPopupLayer('chat-macros', show);
    if (show) {
      render();
      el('close').focus();
    } else toggle.focus();
  }
  toggle.onclick = () => open(view.hidden);
  el('close').onclick = () => open(false);
  el('create').onclick = async () => {
    const name = await appDialog('prompt','New category name');
    if (name !== null) change('create',{name});
  };
  function closeMenu() {
    const index = menuIndex;
    menuIndex = null;
    menu.hidden = true;
    el('customize').setAttribute('aria-expanded','false');
    return index;
  }
  function showMenu(index, x, y) {
    stopRecording();
    if (!state || busy) return;
    menuIndex = index;
    el('menu-name').textContent = state.categories[index];
    el('prefix').value = state.tabs[index].prefix;
    el('color').value = state.tabs[index].color || '#b99760';
    showDuration(state.tabs[index].highlight_seconds);
    el('left').disabled = index === 0;
    el('right').disabled = index === state.categories.length - 1;
    el('delete').disabled = state.categories.length === 1;
    menu.hidden = false;
    menu.style.left = Math.max(8,Math.min(x,innerWidth-menu.offsetWidth-8)) + 'px';
    menu.style.top = Math.max(8,Math.min(y,innerHeight-menu.offsetHeight-8)) + 'px';
    el('customize').setAttribute('aria-expanded',String(index === state.selected));
    el('prefix').focus({preventScroll:true});
  }
  el('customize').onclick = () => {
    if (!state || !menu.hidden) return closeMenu();
    const rect = el('customize').getBoundingClientRect();
    showMenu(state.selected,rect.right-260,rect.bottom+5);
  };
  document.addEventListener('pointerdown', event => {
    if (!menu.hidden && !menu.contains(event.target) && event.target !== el('customize')) closeMenu();
  },true);
  document.addEventListener('focusin', event => {
    if (!menu.hidden && !menu.contains(event.target) && event.target !== el('customize')) closeMenu();
  });
  window.addEventListener('resize',closeMenu);
  view.addEventListener('scroll',closeMenu);
  const style = color => {
    if (menuIndex !== null) change('style',{index:menuIndex,prefix:el('prefix').value,color});
  };
  el('prefix').onchange = () => style(state.tabs[menuIndex]?.color);
  const duration = el('duration');
  function showDuration(seconds) {
    duration.querySelector('[data-custom]')?.remove();
    duration.value = String(seconds);
    if (duration.selectedIndex < 0) {
      const option = new Option(seconds % 60 ? seconds + ' seconds' : (seconds / 60) + ' minutes',String(seconds));
      option.dataset.custom = 'true';
      duration.add(option,duration.options.length - 1);
      duration.value = option.value;
    }
  }
  duration.onchange = async () => {
    const index = menuIndex;
    if (index === null) return;
    let seconds = Number(duration.value);
    if (duration.value === 'custom') {
      closeMenu();
      const input = await appDialog('prompt','Dim sent rows for how many minutes?\nUse 0 to turn off or 0.5 for 30 seconds.',String(state.tabs[index].highlight_seconds / 60));
      if (input === null) return;
      const minutes = input.trim().replace(',','.');
      seconds = Math.round(Number(minutes) * 60);
      if (!/^(?:\d+(?:\.\d*)?|\.\d+)$/.test(minutes) || seconds > 4294967295 || (seconds === 0 && Number(minutes) > 0)) {
        return status('Enter a duration of at least one second, or 0 to turn off.');
      }
    }
    change('highlight',{index,seconds});
  };
  el('color').onchange = () => style(el('color').value);
  el('reset').onclick = () => {
    el('color').value = '#b99760';
    style(null);
  };
  el('rename').onclick = async () => {
    const index = closeMenu();
    const name = await appDialog('prompt','Rename category',state.categories[index]);
    if (name !== null) change('rename',{index,name});
  };
  el('delete').onclick = async () => {
    const index = closeMenu();
    if (await appDialog('confirm','Delete “' + state.categories[index] + '” and all its macros?')) change('delete',{index});
  };
  el('left').onclick = () => change('move',{index:closeMenu(),right:false});
  el('right').onclick = () => change('move',{index:closeMenu(),right:true});
  price.oninput = () => {
    if (!state) return;
    const value = price.value.trim();
    const valid = !value || /^(?:\d+(?:[.,]\d*)?|[.,]\d+)$/.test(value);
    price.setCustomValidity(valid ? '' : 'Enter a non-negative price in Divine.');
    // Clear the effective price for incomplete input so a hotkey cannot quote an old price.
    post('macro',JSON.stringify({action:'price',index:state.selected,value:valid ? value : ''}));
  };
  price.onblur = () => {
    if (state && price.validity.valid) price.value = state.price;
  };
  async function edit(index) {
    const prompt = index === null ? 'New chat message or command' : 'Edit chat message or command';
    const message = await appDialog('prompt',prompt + '\nUse {$} for the service price in Divine.',state.rows[index]?.message || '');
    if (message !== null) change('save',{index,message});
  }
  el('add').onclick = () => edit(null);

  // Update existing rows in place so expiry never interrupts recording or moves focus.
  function paintHighlights() {
    if (!state || view.hidden) return;
    const {sent,next} = state.highlights;
    const recent = new Set(sent);
    const rows = el('list').children;
    state.rows.forEach(({message,preview},index) => {
      const row = rows[index];
      const used = recent.has(index);
      row.classList.toggle('sent',used);
      row.classList.toggle('next',next === index);
      const hint = used ? 'Recently sent. ' : next === index ? 'Next. ' : '';
      row.firstElementChild.setAttribute('aria-label',hint + 'Send to game — ' + (preview ?? message));
    });
  }
  window.setMacroHighlights = marks => {
    if (!state) return;
    state.highlights = marks;
    paintHighlights();
  };

  function render() {
    if (!state || view.hidden) return;
    el('categories').replaceChildren(...state.categories.map((name,index) => {
      const current = state.selected === index;
      const tab = button(name, () => change('select',{index}),current ? 'selected' : '');
      tab.setAttribute('aria-pressed',String(current));
      tab.title = 'Right-click for category settings';
      tab.setAttribute('aria-haspopup','dialog');
      if (state.tabs[index].color) {
        tab.classList.add('tinted');
        tab.style.setProperty('--tab-color',state.tabs[index].color);
      }
      tab.oncontextmenu = event => {
        event.preventDefault();
        const rect = tab.getBoundingClientRect();
        showMenu(index,event.clientX || rect.left,event.clientY || rect.bottom);
      };
      return tab;
    }));
    const prefix = state.tabs[state.selected].prefix;
    el('customize').textContent = 'Category · ' + (prefix || 'As typed') + ' ▾';
    if (document.activeElement !== price || state.error) {
      price.setCustomValidity('');
      price.value = state.price;
    }
    const warnings = [];
    if (!state.enabled) warnings.push('Chat macros are disabled in Options.');
    if (state.unavailable.length) warnings.push('Unavailable shortcuts — ' + state.unavailable.join(', ') + '. Click a shortcut to reassign it.');
    if (!price.validity.valid) warnings.push(price.validationMessage);
    const needsPrice = row => !state.price && row.message.includes('{$}');
    if (state.rows.some(needsPrice)) warnings.push('Set a service price to send macros containing {$}.');
    if (state.rows.some(row => row.preview === null && !needsPrice(row))) warnings.push('Shorten messages over 1024 characters after expansion.');
    el('warning').textContent = warnings.join('\n');
    el('list').replaceChildren(...state.rows.map(({message, hotkey, preview},index) => {
      const row = document.createElement('div');
      const send = button(preview ?? message,() => {
        if (!busy && !recording) post('macro-run',index);
      },'message');
      send.disabled = !state.enabled || preview === null;
      const bind = button(hotkey || 'Set hotkey',() => record(bind,index),'binding','Record a global shortcut');
      bind.classList.toggle('unavailable',state.unavailable.includes(hotkey));
      const remove = button('Delete', async () => {
        if (await appDialog('confirm','Delete this macro?\n\n' + message)) change('remove',{index});
      },'danger');
      row.append(send,bind,button('Edit',() => edit(index)),remove);
      return row;
    }));
    if (!state.rows.length) {
      const hint = document.createElement('p');
      hint.textContent = 'Add a message or command, then click it to send or assign a global hotkey.';
      el('list').append(hint);
    }
    paintHighlights();
  }
  window.setChatMacros = next => {
    stopRecording();
    if (next.error) closeMenu();
    busy = false;
    state = next;
    status(next.error);
    render();
  };
})();
