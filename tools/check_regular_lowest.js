const fs = require('node:fs');
const source = fs.readFileSync('src/main.rs', 'utf8');
const raw = source.match(/fn trade_script\(id: usize\) -> String \{\s*format!\(r#"([\s\S]*?)"#\)\s*\}/)?.[1];
if (!raw) throw new Error('Trade script not found');
const script = raw.replaceAll('{{', '{').replaceAll('}}', '}').replaceAll('{id}', '1');
const selection = script.match(/const regularLowest=\(\)=>\{[\s\S]*?\n        \};/)?.[0];
if (!selection) throw new Error('Regular lowest logic not found');
const run = (prices, rates) => new Function('document', 'listingPrice', 'rates', 'amountText', `${selection};return regularLowest();`)(
  { querySelectorAll: () => prices }, row => row, rates, value => String(value));
const chaos = { amount: 90, currency: 'chaos' }, divine = { amount: 1, currency: 'divine' };
if (run([divine, chaos], { chaos: 1, divine: 150 }) !== '90 chaos') throw new Error('Mixed-currency lowest was wrong');
if (run([chaos, { amount: 50, currency: 'chaos' }], {}) !== '50 chaos') throw new Error('Same-currency lowest was wrong');
if (run([divine, chaos], {}) !== '') throw new Error('Incomparable currencies should not show an inaccurate lowest');
if (run([], {}) !== '') throw new Error('Empty results should clear lowest');
console.log('Regular search lowest OK');
