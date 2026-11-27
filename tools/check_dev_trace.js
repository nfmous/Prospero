const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('src/dev_trace.rs', 'utf8');
const script = source.match(/const SCRIPT:&str=r#"([\s\S]*?)"#;/)?.[1]?.replaceAll('__SESSION_ID__', '7');
if (!script) throw new Error('Development trace script missing');

async function check(mode) {
  const messages = [];
  const price = { innerText: '12 chaos', textContent: '12 chaos' };
  const row = {
    nodeType: 1,
    innerText: 'Example item 12 chaos',
    closest: () => row,
    querySelector: () => price,
    getAttribute: name => name === 'data-id' ? 'trade-1' : null,
  };
  const body = { nodeType: 1, matches: () => false, querySelectorAll: () => [row] };
  class Stream {
    constructor() { this.listeners = new Map(); }
    addEventListener(type, callback) { this.listeners.set(type, callback); }
    emit(type, event = {}) { this.listeners.get(type)?.(event); }
  }
  const context = {
    window: {
      ipc: { postMessage: message => messages.push(message) },
      fetch: () => Promise.resolve({ status: 429, headers: { get: name => name === 'Retry-After' ? '10' : null } }),
      WebSocket: Stream,
      EventSource: Stream,
    },
    document: { readyState: 'complete', body },
    location: { href: `https://www.pathofexile.com/trade/search/test${mode === 'live' ? '/live' : ''}`, pathname: `/trade/search/test${mode === 'live' ? '/live' : ''}` },
    performance: { now: () => 100 },
    MutationObserver: class { observe() {} },
    XMLHttpRequest: class { open() {} send() {} addEventListener() {} getResponseHeader() {} },
    WeakMap,
    Date,
  };
  vm.runInNewContext(script, context);
  await context.window.fetch('/api/trade');
  const stream = new context.window.WebSocket('/live');
  stream.emit('error');
  stream.emit('message', { data: 'abc' });
  const events = messages.map(message => JSON.parse(message.slice('trace:7:'.length)));
  assert.equal(events.length, 4);
  assert.equal(events[0].kind, 'listing');
  assert.equal(events[0].source, mode);
  assert.equal(events[0].trade_id, 'trade-1');
  assert.equal(events[1].kind, 'request');
  assert.equal(events[1].status, 429);
  assert.equal(events[1].rate_headers['Retry-After'], '10');
  assert.equal(events[2].kind, 'stream');
  assert.equal(events[2].phase, 'error');
  assert.equal(events[3].size, 3);
}

Promise.all([check('standard'), check('live')]).then(() => console.log('Development trace events OK')).catch(error => { console.error(error); process.exitCode = 1; });
