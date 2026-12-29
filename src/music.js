// Background music: three original loops made here, plus any audio the person adds.
// One hidden player (player.ps1) follows music.json, so every menu shares the same music.
"use strict";
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const config = require("./config");

const DIR = path.join(config.DATA, "music");
const STATE = path.join(config.DATA, "music.json");
const TYPES = ["mp3", "wav", "m4a", "wma"];
const BUILT_IN = { "santai.wav": "Santai", "epik.wav": "Epik", "sedih.wav": "Sedih" };

const RATE = 22050;
const hz = (note) => 440 * 2 ** ((note - 69) / 12); // MIDI note number

// A mix buffer that wraps around, so a note ringing past the end is heard at the start: seamless loops.
function canvas(seconds) {
  const out = new Float32Array(Math.round(seconds * RATE));
  const add = (at, length, sample) => {
    const start = Math.round(at * RATE);
    for (let i = 0, n = Math.round(length * RATE); i < n; i++) out[(start + i) % out.length] += sample(i / RATE);
  };
  // Harmonics give the colour; attack and release shape it into a harp, a flute or strings.
  const tone = (at, length, note, volume, { harmonics = [1], attack = 0.01, release = 0.2, decay = 0, vibrato = 0 } = {}) => {
    const f = hz(note);
    add(at, length + release, (t) => {
      const envelope = Math.min(1, t / attack) * (t > length ? 1 - (t - length) / release : 1) * Math.exp(-decay * t);
      const phase = 2 * Math.PI * f * t + vibrato * Math.sin(2 * Math.PI * 5 * t);
      let sum = 0;
      for (let h = 0; h < harmonics.length; h++) sum += harmonics[h] * Math.sin((h + 1) * phase);
      return sum * envelope * volume;
    });
  };
  const drum = (at, volume) => add(at, 0.5, (t) => Math.sin(2 * Math.PI * (48 + 70 * Math.exp(-30 * t)) * t) * Math.exp(-9 * t) * volume);
  return { out, tone, drum };
}

const HARP = { harmonics: [1, 0.4, 0.15], attack: 0.005, decay: 2.2, release: 0.6 };
const FLUTE = { harmonics: [1, 0.15], attack: 0.12, release: 0.5, vibrato: 0.12 };
const STRINGS = { harmonics: [1, 0.5, 0.3, 0.18, 0.1], attack: 0.4, release: 0.8, vibrato: 0.05 };
const BRASS = { harmonics: [1, 0.7, 0.5, 0.35, 0.2], attack: 0.05, release: 0.15 };

// Chords are MIDI notes; melodies are [note, beats], 0 being a rest.
function compose({ bpm, chords, melody, lead, leadVolume, part }) {
  const beat = 60 / bpm;
  const score = canvas(chords.length * 4 * beat);
  chords.forEach((chord, bar) => part(score, chord, bar * 4 * beat, beat));
  let at = 0;
  for (const [note, beats] of melody) {
    if (note) score.tone(at, beats * beat * 0.95, note, leadVolume, lead);
    at += beats * beat;
  }
  return score.out;
}

const SONGS = {
  // A harp walking through D major under a flute.
  "santai.wav": {
    bpm: 72, lead: FLUTE, leadVolume: 0.16,
    chords: [[50, 57, 62, 66], [55, 59, 62, 67], [47, 54, 59, 62], [45, 52, 57, 61], [50, 57, 62, 66], [55, 59, 62, 67], [45, 52, 57, 61], [50, 57, 62, 66]],
    melody: [[78, 2], [76, 1], [74, 1], [71, 3], [74, 1], [74, 2], [78, 2], [76, 4], [81, 2], [78, 2], [79, 3], [78, 1], [76, 2], [73, 2], [74, 4]],
    part(score, chord, at, beat) {
      [0, 1, 2, 3, 2, 3, 1, 2].forEach((n, i) => score.tone(at + (i * beat) / 2, beat / 2, chord[n] + 12, 0.11, HARP));
      score.tone(at, beat * 4, chord[0], 0.07, STRINGS);
    },
  },
  // War drums, a driving string figure and a horn call in D minor.
  "epik.wav": {
    bpm: 108, lead: BRASS, leadVolume: 0.11,
    chords: [[38, 50, 57, 62, 65], [34, 46, 53, 58, 62], [41, 53, 57, 60, 65], [36, 48, 55, 60, 64], [38, 50, 57, 62, 65], [43, 55, 58, 62, 67], [34, 46, 53, 58, 62], [45, 57, 61, 64, 69]],
    melody: [[62, 1.5], [69, 0.5], [69, 2], [70, 1.5], [69, 0.5], [65, 2], [72, 2], [69, 1], [72, 1], [76, 3], [72, 1], [74, 1.5], [69, 0.5], [74, 2], [79, 2], [77, 1], [74, 1], [77, 3], [74, 1], [73, 4]],
    part(score, chord, at, beat) {
      for (let i = 0; i < 8; i++) score.tone(at + (i * beat) / 2, beat * 0.3, chord[i % 2 ? 2 : 1], i % 2 ? 0.05 : 0.09, BRASS);
      for (const note of chord.slice(2)) score.tone(at, beat * 4, note, 0.045, STRINGS);
      score.tone(at, beat * 4, chord[0], 0.1, STRINGS);
      for (const [when, volume] of [[0, 0.5], [1.5, 0.25], [2, 0.4], [3, 0.25], [3.5, 0.3]]) score.drum(at + when * beat, volume);
    },
  },
  // Slow strings and a single voice in A minor.
  "sedih.wav": {
    bpm: 56, lead: FLUTE, leadVolume: 0.17,
    chords: [[45, 57, 60, 64], [41, 53, 57, 60], [36, 52, 55, 60], [43, 55, 59, 62], [45, 57, 60, 64], [38, 50, 53, 57], [40, 52, 56, 59], [45, 57, 60, 64]],
    melody: [[76, 3], [74, 1], [72, 3], [69, 1], [67, 2], [72, 2], [71, 4], [72, 2], [76, 2], [77, 3], [74, 1], [71, 2], [68, 2], [69, 4]],
    part(score, chord, at, beat) {
      for (const note of chord) score.tone(at, beat * 4, note, 0.055, STRINGS);
      [1, 2, 3, 2].forEach((n, i) => score.tone(at + i * beat, beat, chord[n] + 12, 0.05, HARP));
    },
  },
};

// Mono 16-bit WAV, scaled so the loudest moment sits just under clipping.
function wav(samples) {
  let peak = 0;
  for (const s of samples) peak = Math.max(peak, Math.abs(s));
  const file = Buffer.alloc(44 + samples.length * 2);
  file.write("RIFF", 0);
  file.writeUInt32LE(36 + samples.length * 2, 4);
  file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16);
  file.writeUInt16LE(1, 20);
  file.writeUInt16LE(1, 22);
  file.writeUInt32LE(RATE, 24);
  file.writeUInt32LE(RATE * 2, 28);
  file.writeUInt16LE(2, 32);
  file.writeUInt16LE(16, 34);
  file.write("data", 36);
  file.writeUInt32LE(samples.length * 2, 40);
  samples.forEach((s, i) => file.writeInt16LE(Math.round((s / peak) * 29000), 44 + i * 2));
  return file;
}

// Written by the installer; a song already on disk (and maybe playing) is left alone.
function build() {
  fs.mkdirSync(DIR, { recursive: true });
  for (const [name, song] of Object.entries(SONGS)) {
    const file = path.join(DIR, name);
    if (!fs.existsSync(file)) fs.writeFileSync(file, wav(compose(song)));
  }
}

const state = () => ({ on: false, track: "santai.wav", volume: 40, ...config.readJson(STATE, {}) });

// Starting twice is harmless: the player holds a lock and the second one exits.
function start() {
  if (!state().on) return;
  // Node can't detach PowerShell (it exits at once without a console), so a short-lived
  // PowerShell starts the player, which then outlives this process.
  const quote = (s) => `'${s.replaceAll("'", "''")}'`;
  const args = `-NoProfile -STA -ExecutionPolicy Bypass -File "${path.join(__dirname, "player.ps1")}" -Data "${config.DATA}"`;
  const child = spawn("powershell", ["-NoProfile", "-Command", `Start-Process powershell -WindowStyle Hidden -ArgumentList ${quote(args)}`],
    { stdio: "ignore", windowsHide: true });
  child.on("error", (error) => console.error(error.message));
  child.unref();
}

function set(patch) {
  fs.mkdirSync(config.DATA, { recursive: true });
  fs.writeFileSync(STATE, JSON.stringify({ ...state(), ...patch }));
  start();
}

// Built-in songs first, then whatever was added.
function tracks() {
  let files = [];
  try { files = fs.readdirSync(DIR).filter((f) => TYPES.includes(path.extname(f).slice(1).toLowerCase())); } catch {}
  const order = Object.keys(BUILT_IN);
  files.sort((a, b) => (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99) || a.localeCompare(b));
  return files.map((file) => ({ file, name: BUILT_IN[file] ?? path.parse(file).name }));
}

function add(source) {
  const file = path.basename(source);
  if (!TYPES.includes(path.extname(file).slice(1).toLowerCase())) throw new Error(`Format yang bisa diputar: ${TYPES.join(", ")}.`);
  fs.mkdirSync(DIR, { recursive: true });
  fs.copyFileSync(source, path.join(DIR, file));
  return file;
}

module.exports = { DIR, TYPES, build, state, set, start, tracks, add };
