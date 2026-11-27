const fs = require('node:fs');
const path = require('node:path');

const input = process.argv[2] || path.join('dev', 'data', 'trade-trace.jsonl');
if (!fs.existsSync(input)) {
  console.error(`No trace found at ${input}. Run dev/Prospero.exe with trade searches first.`);
  process.exit(1);
}

const groups = new Map();
let records = 0;
let invalid = 0;
for (const line of fs.readFileSync(input, 'utf8').split(/\r?\n/)) {
  if (!line.trim()) continue;
  let record;
  try { record = JSON.parse(line); } catch { invalid++; continue; }
  const event = record.event || {};
  const timestamp = Number(record.recorded_unix_ms || event.client_ms);
  if (!Number.isFinite(timestamp)) { invalid++; continue; }
  const minute = new Date(Math.floor(timestamp / 60000) * 60000).toISOString();
  const source = event.source || (record.session_live ? 'live' : 'standard');
  const window = `${record.window_id || '?'} ${record.window_title || ''}`.trim();
  const key = JSON.stringify([minute, window, source]);
  if (!groups.has(key)) groups.set(key, { minute, window, source, listings: 0, requests: 0, limited: 0, failed: 0, streamMessages: 0, streamErrors: 0, duration: [], lastRate: '' });
  const group = groups.get(key);
  records++;
  if (event.kind === 'listing') group.listings++;
  if (event.kind === 'request') {
    group.requests++;
    if (event.status === 429) group.limited++;
    if (event.status === 0 || event.status >= 400) group.failed++;
    if (Number.isFinite(event.duration_ms)) group.duration.push(event.duration_ms);
    if (event.rate_headers && Object.keys(event.rate_headers).length) group.lastRate = JSON.stringify(event.rate_headers);
  }
  if (event.kind === 'stream') {
    if (event.phase === 'message') group.streamMessages++;
    if (event.phase === 'error' || event.phase === 'close') group.streamErrors++;
  }
}

const rows = [...groups.values()].sort((a, b) => a.minute.localeCompare(b.minute) || a.window.localeCompare(b.window)).map(group => {
  const durations = group.duration.sort((a, b) => a - b);
  const p95 = durations.length ? durations[Math.ceil(durations.length * .95) - 1] : null;
  return {
    minute_utc: group.minute,
    window: group.window,
    source: group.source,
    listings: group.listings,
    requests: group.requests,
    http_429: group.limited,
    failed: group.failed,
    stream_messages: group.streamMessages,
    stream_errors: group.streamErrors,
    p95_ms: p95,
    last_rate_headers: group.lastRate.slice(0, 120),
  };
});
console.log(`Trace: ${input} | records: ${records} | invalid lines: ${invalid}`);
console.table(rows);
