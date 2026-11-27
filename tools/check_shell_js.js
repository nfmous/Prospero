const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync('src/main.rs', 'utf8');
const html = source.match(/let shell_html = r##"([\s\S]*?)"##;/)?.[1];
if (!html) throw new Error('Shell HTML not found');
const script = html.match(/<script>([\s\S]*?)<\/script>/)?.[1];
if (!script) throw new Error('Shell script not found');
new vm.Script(script);
console.log('Shell JavaScript syntax OK');
