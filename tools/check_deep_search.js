const assert = require('node:assert/strict');
const fs = require('node:fs');

const source = fs.readFileSync('src/main.rs', 'utf8');
const trade = source.match(/fn trade_script\(id: usize\) -> String \{\s*format!\(r#"([\s\S]*?)"#\)\s*\}/);
assert.ok(trade, 'Trade script found');
const script = trade[1].replaceAll('{{', '{').replaceAll('}}', '}').replaceAll('{id}', '1');
const start = script.indexOf('let deepActive=');
const end = script.indexOf('const cheapestListing=', start);
assert.ok(start >= 0 && end > start, 'Deep Search controller found');

let now = 10000;
let clickCount = 0;
const rows = [];
const messages = [];
const loadMore = {
  textContent: 'Load More',
  disabled: false,
  getAttribute: () => null,
  getClientRects: () => [1],
  click: () => { clickCount++; },
};
const document = {
  querySelectorAll: selector => selector.includes('row[data-id]') ? rows : [loadMore],
  querySelector: () => ({}),
};
const deepButton = {};
const deepPageLimit = { value: '3' };
const location = { href: 'https://www.pathofexile.com/trade/search/test' };
const DateMock = { now: () => now };
const controller = new Function('document', 'deepButton', 'deepPageLimit', 'location', 'travelStatus', 'setInterval', 'clearInterval', 'Date',
  `${script.slice(start, end)};return {tickDeepSearch}`)(document, deepButton, deepPageLimit, location,
  message => messages.push(message), () => 1, () => {}, DateMock);

deepButton.onclick();
assert.equal(clickCount, 1, 'First page requested immediately');
now += 500;
controller.tickDeepSearch();
assert.equal(clickCount, 1, 'No second request while first is pending');
rows.push({ getAttribute: () => 'first' });
controller.tickDeepSearch();
now += 999;
controller.tickDeepSearch();
assert.equal(clickCount, 1, 'At least one second between completed pages');
now += 1;
controller.tickDeepSearch();
assert.equal(clickCount, 2);
rows.push({ getAttribute: () => 'second' });
controller.tickDeepSearch();
now += 10000;
controller.tickDeepSearch();
assert.equal(clickCount, 2, 'Page limit is enforced');
assert.match(messages.at(-1), /loaded 3 pages/);
console.log('Deep Search pacing and page cap OK');
