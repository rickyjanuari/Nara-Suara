import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { normalizeNumbers, parseScenes, applyDictionary } = require("../src/normalize.js");

test("normalizeNumbers converts Indonesian currency and percentages", () => {
  assert.equal(
    normalizeNumbers("Modal Rp500.000 untung 20%", "id"),
    "Modal lima ratus ribu rupiah untung dua puluh persen"
  );
  assert.equal(
    normalizeNumbers("Omzet Rp30.000.000", "id"),
    "Omzet tiga puluh juta rupiah"
  );
});

test("normalizeNumbers converts English numbers", () => {
  const out = normalizeNumbers("Profit is 1,500 dollars and 25%", "en");
  assert.match(out, /one thousand five hundred/);
  assert.match(out, /twenty-five percent/);
});

test("normalizeNumbers converts Sundanese currency and percentages", () => {
  assert.equal(
    normalizeNumbers("Harga Rp5.000, diskon 15%, omzet Rp1.000.000", "su"),
    "Harga lima rébu rupiah, diskon lima belas persén, omzet sajuta rupiah"
  );
  assert.equal(
    normalizeNumbers("Aya 3 gelas jeung 4 piring", "su"),
    "Aya tilu gelas jeung opat piring"
  );
});

test("parseScenes splits tagged scenes and extracts roles", () => {
  const script = `[Hook] Halo semuanya!

[Hitungan] Modal Rp5.000 per cup.

[Penutup] Mulai sekarang.`;
  const scenes = parseScenes(script);
  assert.equal(scenes.length, 3);
  assert.equal(scenes[0].role, "hook");
  assert.equal(scenes[1].role, "numbers");
  assert.equal(scenes[2].role, "closing");
});

test("parseScenes extracts speaker prefix for dialogue mode", () => {
  const script = `Ricky: Halo, apa kabar?\n\n[Isi] Teman: Baik banget!`;
  const scenes = parseScenes(script);
  assert.equal(scenes[0].speaker, "Ricky");
  assert.equal(scenes[0].text, "Halo, apa kabar?");
  assert.equal(scenes[1].speaker, "Teman");
  assert.equal(scenes[1].text, "Baik banget!");
});

test("applyDictionary replaces whole words case-insensitively", () => {
  const dict = [
    { word: "UI", spoken: "yu-ai" },
    { word: "VoxCPM", spoken: "voks si pi em" },
  ];
  assert.equal(
    applyDictionary("UI di VoxCPM sangat cepat.", dict),
    "yu-ai di voks si pi em sangat cepat."
  );
});

const { parseCsv } = require("../src/normalize.js");
test("parseCsv handles quoted commas, newlines, escaped quotes", () => {
  const { jobs, errors } = parseCsv(
    'judul,teks,suara,gaya\n"Halo, dunia","Baris satu\nbaris ""dua""",ricky,ceria\nKosong,,,');
  assert.equal(jobs.length, 1);
  assert.equal(jobs[0].judul, "Halo, dunia");
  assert.equal(jobs[0].teks, 'Baris satu\nbaris "dua"');
  assert.equal(jobs[0].suara, "ricky");
  assert.equal(errors.length, 1);
  assert.equal(parseCsv("judul,suara\nA,ricky").jobs.length, 0);
});
