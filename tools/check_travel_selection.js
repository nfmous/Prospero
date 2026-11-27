const fs = require('node:fs');
const source = fs.readFileSync('src/main.rs', 'utf8');
const raw = source.match(/fn trade_script\(id: usize\) -> String \{\s*format!\(r#"([\s\S]*?)"#\)\s*\}/)?.[1];
if (!raw) throw new Error('Trade script not found');
const script = raw.replaceAll('{{', '{').replaceAll('}}', '}').replaceAll('{id}', '1');
const selection = script.match(/const cheapestListing=limit=>\{[\s\S]*?\n        \};/)?.[0];
if (!selection) throw new Error('Cheapest-listing logic not found');

function select(listings, rates, limit = null, unavailableListings = new Set()) {
  const document = { querySelector: () => ({ querySelectorAll: () => listings }) };
  const directButton = row => row.button;
  const listingPrice = row => row.price;
  return new Function('document', 'rates', 'directButton', 'listingPrice', 'limit', 'unavailableListings', `${selection};return cheapestListing(limit);`)(document, rates, directButton, listingPrice, limit, unavailableListings);
}

const row = (id, amount, currency) => ({ button: {}, price: { amount, currency }, getAttribute: () => id, classList: { contains: () => false } });
const divine = row('divine-listing', 1, 'divine');
const chaos = row('chaos-listing', 100, 'chaos');
if (select([divine, chaos], { divine: 150, chaos: 1 }).row !== chaos) throw new Error('Mixed-currency cheapest listing was wrong');
if (!select([divine, chaos], {}).error) throw new Error('Missing rates should block mixed-currency travel');
if (select([row('cheap', 5, 'chaos'), chaos], {}).price.amount !== 5) throw new Error('Same-currency prices were not compared');
if (select([divine, chaos], { divine: 150, chaos: 1 }, { amount: 120, currency: 'chaos' }).row !== chaos) throw new Error('Threshold did not filter expensive listing');
if (!select([divine, chaos], { divine: 150, chaos: 1 }, { amount: 50, currency: 'chaos' }).error) throw new Error('Threshold should reject every listing');
if (select([divine, chaos], { divine: 150, chaos: 1 }, null, new Set(['chaos-listing'])).row !== divine) throw new Error('Unavailable cheapest listing was not skipped');
console.log('Travel selection OK');
