const assert = require('node:assert/strict');
const fs = require('node:fs');

const source = fs.readFileSync('src/main.rs', 'utf8');
const trade = source.match(/fn trade_script\(id: usize\) -> String \{\s*format!\(r#"([\s\S]*?)"#\)\s*\}/);
assert.ok(trade, 'Trade script found');
const script = trade[1].replaceAll('{{', '{').replaceAll('}}', '}').replaceAll('{id}', '1');
const start = script.indexOf('const sellerName=row=>');
const end = script.indexOf('const tradeTools=', start);
assert.ok(start >= 0 && end > start, 'Seller grouping functions found');

const rows = [
  { id: 'a', account: 'Alice', price: 5 },
  { id: 'b', account: 'Bob', price: 1 },
  { id: 'c', account: 'Alice', price: 2 },
  { id: 'c', account: 'Alice', price: 2 },
];
for (const row of rows) {
  row.getAttribute = name => name === 'data-id' ? row.id : null;
  row.querySelector = selector => selector.includes('/account/view-profile/') ? { textContent: row.account } : null;
  row.classList = { contains: () => false };
}
const document = {
  querySelectorAll: () => rows,
  querySelector: () => ({ querySelectorAll: () => rows }),
};
const { sellerName, sellerGroups } = new Function('document', `${script.slice(start, end)};return {sellerName,sellerGroups}`)(document);
assert.deepEqual(sellerGroups().map(group => [group.name, group.rows.length]), [['Alice', 2], ['Bob', 1]]);

const travelStart = script.indexOf('const cheapestListing=', end);
const travelEnd = script.indexOf('const travelCheapest=', travelStart);
assert.ok(travelStart >= 0 && travelEnd > travelStart, 'Travel selection found');
const cheapestListing = new Function('document', 'sellerName', 'directButton', 'listingPrice', 'unavailableListings', 'rates', `${script.slice(travelStart, travelEnd)};return cheapestListing`)(
  document, sellerName, () => ({}), row => ({ currency: 'chaos', amount: row.price }), new Set(), {}
);
assert.equal(cheapestListing(null, sellerGroups()[0].name).row.id, 'c');
rows.splice(2);
assert.deepEqual(sellerGroups().map(group => group.name), ['Alice', 'Bob'], 'Ties keep search result order');
console.log('Seller grouping and travel selection OK');
