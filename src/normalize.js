// Number normalization + scene parsing for NaraSuara.
// Works in browser (window.SuaraNormalize) and Node (module.exports) for tests.
(function (global) {
  "use strict";

  const ID_ONES = ["nol","satu","dua","tiga","empat","lima","enam","tujuh","delapan","sembilan","sepuluh","sebelas"];
  function idBelow1000(n) {
    let out = "";
    const ratus = Math.floor(n / 100), sisa = n % 100;
    if (ratus === 1) out += "seratus";
    else if (ratus > 1) out += ID_ONES[ratus] + " ratus";
    if (sisa > 0) {
      if (out) out += " ";
      if (sisa < 12) out += ID_ONES[sisa];
      else if (sisa < 20) out += ID_ONES[sisa - 10] + " belas";
      else {
        out += ID_ONES[Math.floor(sisa / 10)] + " puluh";
        if (sisa % 10) out += " " + ID_ONES[sisa % 10];
      }
    }
    return out;
  }
  function idWords(n) {
    n = Math.round(n);
    if (n === 0) return "nol";
    if (n < 0) return "minus " + idWords(-n);
    const scales = [[1e12, "triliun"], [1e9, "miliar"], [1e6, "juta"], [1e3, "ribu"]];
    let out = "";
    for (const [v, name] of scales) {
      if (n >= v) {
        const q = Math.floor(n / v);
        out += (v === 1000 && q === 1 ? "seribu" : idWords(q) + " " + name) + " ";
        n %= v;
      }
    }
    if (n > 0) out += idBelow1000(n);
    return out.trim();
  }

  const EN_ONES = ["zero","one","two","three","four","five","six","seven","eight","nine","ten","eleven","twelve","thirteen","fourteen","fifteen","sixteen","seventeen","eighteen","nineteen"];
  const EN_TENS = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
  function enBelow1000(n) {
    let out = "";
    const h = Math.floor(n / 100), r = n % 100;
    if (h) out += EN_ONES[h] + " hundred";
    if (r) {
      if (out) out += " ";
      if (r < 20) out += EN_ONES[r];
      else out += EN_TENS[Math.floor(r / 10)] + (r % 10 ? "-" + EN_ONES[r % 10] : "");
    }
    return out;
  }
  function enWords(n) {
    n = Math.round(n);
    if (n === 0) return "zero";
    if (n < 0) return "minus " + enWords(-n);
    const scales = [[1e12, "trillion"], [1e9, "billion"], [1e6, "million"], [1e3, "thousand"]];
    let out = "";
    for (const [v, name] of scales) {
      if (n >= v) {
        out += enWords(Math.floor(n / v)) + " " + name + " ";
        n %= v;
      }
    }
    if (n > 0) out += enBelow1000(n);
    return out.trim();
  }

  // Parse an Indonesian-formatted number string: 30.000.000 / 1.500 / 2,5 / 6,4
  function parseIdNumber(s) {
    s = s.trim();
    if (s.includes(",")) {
      const [a, b] = s.split(",");
      return { value: parseFloat(a.replace(/\./g, "") + "." + b), intPart: a.replace(/\./g, ""), frac: b };
    }
    return { value: parseFloat(s.replace(/\./g, "")), intPart: s.replace(/\./g, ""), frac: null };
  }
  function idDecimalWords(s) {
    const p = parseIdNumber(s);
    let out = idWords(parseInt(p.intPart, 10) || 0);
    if (p.frac) out += " koma " + p.frac.split("").map((d) => ID_ONES[+d]).join(" ");
    return out;
  }
  // English-formatted: 1,500 / 2.5 ; also accept Indonesian thousand dots (Rp5.000)
  function parseEnNumber(s) {
    s = s.trim();
    if (/^\d{1,3}([.,]\d{3})+$/.test(s)) return { value: parseFloat(s.replace(/[.,]/g, "")), frac: null };
    if (/^\d+\.\d+$/.test(s)) {
      const [a, b] = s.split(".");
      return { value: parseFloat(s), intPart: a, frac: b };
    }
    return { value: parseFloat(s.replace(/,/g, "")), frac: null };
  }
  function enDecimalWords(s) {
    const p = parseEnNumber(s);
    if (p.frac) return enWords(parseInt(p.intPart, 10)) + " point " + p.frac.split("").map((d) => EN_ONES[+d]).join(" ");
    return enWords(p.value);
  }

  const ID_SUFFIX = { ribu: "ribu", rb: "ribu", juta: "juta", jt: "juta", miliar: "miliar", m: "miliar" };
  const EN_SUFFIX = { ribu: "thousand", rb: "thousand", juta: "million", jt: "million", miliar: "billion" };

  function normalizeId(text) {
    let t = text;
    // Rp amounts, optional scale suffix (Rp6,4 juta / Rp500 ribu / Rp30.000.000)
    t = t.replace(/Rp\.?\s*([\d][\d.]*(?:,\d+)?)(?:[ \t]+(juta|ribu|miliar|jt|rb)\b)?/gi,
      (m, num, suffix) => {
        if (suffix) return `${idDecimalWords(num)} ${ID_SUFFIX[suffix.toLowerCase()]} rupiah`;
        return `${idDecimalWords(num)} rupiah`;
      });
    // percentages
    t = t.replace(/(\d+(?:,\d+)?)\s*%/g, (m, num) => `${idDecimalWords(num)} persen`);
    // plain numbers: thousand-separated, decimal-comma, or integer
    t = t.replace(/\b\d{1,3}(?:\.\d{3})+(?:,\d+)?\b|\b\d+,\d+\b|\b\d+\b/g,
      (m) => idDecimalWords(m));
    return t;
  }

  function normalizeEn(text) {
    let t = text;
    t = t.replace(/Rp\.?\s*(\d[\d.,]*\d|\d)(?:[ \t]+(juta|ribu|miliar|jt|rb)\b)?/gi,
      (m, num, suffix) => {
        if (suffix) return `${enDecimalWords(num)} ${EN_SUFFIX[suffix.toLowerCase()]} rupiah`;
        return `${enDecimalWords(num)} rupiah`;
      });
    t = t.replace(/(\d+(?:\.\d+)?)\s*%/g, (m, num) => `${enDecimalWords(num)} percent`);
    t = t.replace(/\b\d{1,3}(?:,\d{3})+(?:\.\d+)?\b|\b\d+\.\d+\b|\b\d+\b/g,
      (m) => enDecimalWords(m));
    return t;
  }

  const SU_ONES = ["nol","hiji","dua","tilu","opat","lima","genep","tujuh","dalapan","salapan","sapuluh","sabelas"];
  function suBelow1000(n) {
    let out = "";
    const ratus = Math.floor(n / 100), sisa = n % 100;
    if (ratus === 1) out += "saratus";
    else if (ratus > 1) out += SU_ONES[ratus] + " ratus";
    if (sisa > 0) {
      if (out) out += " ";
      if (sisa < 12) out += SU_ONES[sisa];
      else if (sisa < 20) out += SU_ONES[sisa - 10] + " belas";
      else {
        out += SU_ONES[Math.floor(sisa / 10)] + " puluh";
        if (sisa % 10) out += " " + SU_ONES[sisa % 10];
      }
    }
    return out;
  }
  function suWords(n) {
    n = Math.round(n);
    if (n === 0) return "nol";
    if (n < 0) return "minus " + suWords(-n);
    const scales = [[1e12, "triliun"], [1e9, "miliar"], [1e6, "juta"], [1e3, "rébu"]];
    let out = "";
    for (const [v, name] of scales) {
      if (n >= v) {
        const q = Math.floor(n / v);
        out += (v === 1000 && q === 1 ? "sarébu" : (v === 1e6 && q === 1 ? "sajuta" : suWords(q) + " " + name)) + " ";
        n %= v;
      }
    }
    if (n > 0) out += suBelow1000(n);
    return out.trim();
  }
  function suDecimalWords(s) {
    const p = parseIdNumber(s);
    let out = suWords(parseInt(p.intPart, 10) || 0);
    if (p.frac) out += " koma " + p.frac.split("").map((d) => SU_ONES[+d]).join(" ");
    return out;
  }
  const SU_SUFFIX = { ribu: "rébu", rb: "rébu", rebu: "rébu", rébu: "rébu", juta: "juta", jt: "juta", miliar: "miliar", m: "miliar" };
  function normalizeSu(text) {
    let t = text;
    t = t.replace(/Rp\.?\s*([\d][\d.]*(?:,\d+)?)(?:[ \t]+(juta|ribu|rebu|rébu|miliar|jt|rb)\b)?/gi,
      (m, num, suffix) => {
        if (suffix) return `${suDecimalWords(num)} ${SU_SUFFIX[suffix.toLowerCase()]} rupiah`;
        return `${suDecimalWords(num)} rupiah`;
      });
    t = t.replace(/(\d+(?:,\d+)?)\s*%/g, (m, num) => `${suDecimalWords(num)} persén`);
    t = t.replace(/\b\d{1,3}(?:\.\d{3})+(?:,\d+)?\b|\b\d+,\d+\b|\b\d+\b/g,
      (m) => suDecimalWords(m));
    return t;
  }

  function normalizeNumbers(text, lang) {
    if (lang === "en") return normalizeEn(text);
    if (lang === "su") return normalizeSu(text);
    return normalizeId(text);
  }

  const MARKER_ROLE = {
    hook: "hook", pembuka: "hook", opening: "hook",
    isi: "explanation", penjelasan: "explanation", narasi: "explanation",
    hitungan: "numbers", angka: "numbers", contoh: "explanation",
    penutup: "closing", closing: "closing", klimaks: "climax",
  };

  function parseScenes(script) {
    const blocks = script.split(/\n\s*\n/).map((b) => b.trim()).filter(Boolean);
    return blocks.map((block, i) => {
      let role = null;
      let text = block.replace(/\s*\n\s*/g, " ").trim();
      const m = text.match(/^\[([^\]]+)\]\s*/);
      if (m) {
        role = MARKER_ROLE[m[1].trim().toLowerCase()] || null;
        text = text.slice(m[0].length).trim();
      }
      let speaker = null;
      const sp = text.match(/^([\p{L}\p{N}][\p{L}\p{N} _-]{0,23}):\s+(.+)$/u);
      if (sp && !/^https?$/i.test(sp[1])) {
        speaker = sp[1].trim();
        text = sp[2].trim();
      }
      if (!role) {
        if (i === 0) role = "hook";
        else if (i === blocks.length - 1 && blocks.length > 1) role = "closing";
        else if (/Rp|\d|%/.test(text)) role = "numbers";
        else role = "explanation";
      }
      return { text, role, speaker };
    });
  }

  // Pronunciation dictionary: [{word, spoken}] applied before number
  // normalization. Longest phrase first, case-insensitive, word-boundary
  // aware so "AI" does not rewrite inside other words.
  function applyDictionary(text, dict) {
    if (!text || !Array.isArray(dict) || !dict.length) return text;
    const entries = dict
      .filter((e) => e && e.word && e.spoken)
      .sort((a, b) => b.word.length - a.word.length);
    let out = text;
    for (const e of entries) {
      const esc = e.word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      const re = new RegExp(`(?<![\\p{L}\\p{N}])${esc}(?![\\p{L}\\p{N}])`, "giu");
      out = out.replace(re, e.spoken);
    }
    return out;
  }


  // Batch CSV: header judul,teks,suara,gaya (suara/gaya opsional).
  // Mendukung quoting RFC4180: koma & newline di dalam "...", "" = kutip.
  function parseCsv(text) {
    const rows = [];
    let row = [], field = "", inQuotes = false;
    const src = String(text || "").replace(/^\uFEFF/, "");
    for (let i = 0; i < src.length; i++) {
      const c = src[i];
      if (inQuotes) {
        if (c === '"') {
          if (src[i + 1] === '"') { field += '"'; i++; }
          else inQuotes = false;
        } else field += c;
      } else if (c === '"') inQuotes = true;
      else if (c === ",") { row.push(field); field = ""; }
      else if (c === "\n" || c === "\r") {
        if (c === "\r" && src[i + 1] === "\n") i++;
        row.push(field); field = "";
        if (row.some((f) => f.trim() !== "")) rows.push(row);
        row = [];
      } else field += c;
    }
    row.push(field);
    if (row.some((f) => f.trim() !== "")) rows.push(row);
    if (!rows.length) return { jobs: [], errors: ["CSV kosong."] };
    const header = rows[0].map((h) => h.trim().toLowerCase());
    const idx = (name) => header.indexOf(name);
    const iJudul = idx("judul"), iTeks = idx("teks"),
          iSuara = idx("suara"), iGaya = idx("gaya");
    if (iTeks < 0) return { jobs: [], errors: ["Kolom 'teks' wajib ada di header CSV."] };
    const jobs = [], errors = [];
    rows.slice(1).forEach((r, n) => {
      const teks = (r[iTeks] || "").trim();
      if (!teks) { errors.push(`Baris ${n + 2}: teks kosong, dilewati.`); return; }
      jobs.push({
        judul: (iJudul >= 0 && r[iJudul].trim()) || `Batch ${n + 1}`,
        teks,
        suara: iSuara >= 0 ? r[iSuara].trim() : "",
        gaya: iGaya >= 0 ? r[iGaya].trim() : "",
      });
    });
    return { jobs, errors };
  }

  const api = { normalizeNumbers, parseScenes, idWords, enWords, applyDictionary, parseCsv };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  global.SuaraNormalize = api;
})(typeof window !== "undefined" ? window : globalThis);
