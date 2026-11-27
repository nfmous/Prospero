const fs = require('node:fs');
const path = require('node:path');
const folder = path.join(__dirname, '..', 'sounds');
fs.mkdirSync(folder, { recursive: true });
const rate = 22050;
const presets = {
  'soft.wav': [[660, .13], [880, .16]],
  'bell.wav': [[880, .20], [1320, .24]],
  'chime.wav': [[523, .13], [784, .13], [1047, .23]],
};
for (const [name, notes] of Object.entries(presets)) {
  const samples = [];
  for (const [frequency, duration] of notes) {
    const count = Math.round(rate * duration);
    for (let i = 0; i < count; i++) {
      const t = i / rate;
      const envelope = Math.min(1, i / (rate * .012)) * Math.exp(-5 * t / duration);
      const wave = .24 * envelope * (Math.sin(2 * Math.PI * frequency * t) + .25 * Math.sin(4 * Math.PI * frequency * t));
      samples.push(Math.max(-32768, Math.min(32767, Math.round(wave * 32767))));
    }
  }
  const data = Buffer.alloc(44 + samples.length * 2);
  data.write('RIFF', 0); data.writeUInt32LE(data.length - 8, 4);
  data.write('WAVEfmt ', 8); data.writeUInt32LE(16, 16);
  data.writeUInt16LE(1, 20); data.writeUInt16LE(1, 22);
  data.writeUInt32LE(rate, 24); data.writeUInt32LE(rate * 2, 28);
  data.writeUInt16LE(2, 32); data.writeUInt16LE(16, 34);
  data.write('data', 36); data.writeUInt32LE(samples.length * 2, 40);
  samples.forEach((sample, index) => data.writeInt16LE(sample, 44 + index * 2));
  fs.writeFileSync(path.join(folder, name), data);
}
