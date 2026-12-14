const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { normalizeNumbers, parseScenes } = window.SuaraNormalize;

const $ = (id) => document.getElementById(id);

// ---------------- Profil Channel ----------------
const PROFILES = {
  umum: {
    label: "Umum (Indonesia)", lang: "id",
    defaultControl: "clear neutral Indonesian narration, natural pace",
    styles: [
      { role: "hook", label: "Hook penasaran & sedikit cepat", control: "curious, slightly faster, engaging tone" },
      { role: "explanation", label: "Penjelasan tenang", control: "calm, clear explanation, steady pace" },
      { role: "numbers", label: "Hitungan tegas, jeda di angka", control: "firm and clear, slight pauses around numbers" },
      { role: "closing", label: "Penutup meyakinkan", control: "confident, convincing closing tone" },
      { role: "energy", label: "Semangat", control: "energetic, upbeat, enthusiastic" },
      { role: "relaxed", label: "Santai", control: "relaxed, friendly, conversational" },
    ],
    example: `[Hook] Kenapa kebanyakan orang gagal konsisten membuat konten?

[Isi] Bukan karena tidak punya ide, tapi karena menunggu semuanya sempurna. Padahal satu video sederhana yang selesai jauh lebih berharga daripada sepuluh rencana yang tidak pernah jalan.

[Hitungan] Kalau kamu upload 3 video per minggu, dalam 1 tahun ada 156 video. Dari situ, cukup 20% yang meledak untuk mengubah channel kamu.

[Penutup] Jadi mulai dari video berikutnya. Selesai dulu, sempurna belakangan.`,
  },
  mental: {
    label: "Mental Dagang", lang: "id",
    defaultControl: "confident Indonesian business narration, clear and firm",
    styles: [
      { role: "hook", label: "Hook penasaran & sedikit cepat", control: "curious, slightly faster, engaging tone" },
      { role: "explanation", label: "Penjelasan tenang", control: "calm, clear explanation, steady pace" },
      { role: "numbers", label: "Hitungan tegas, jeda di angka", control: "firm and clear, slight pauses around numbers" },
      { role: "closing", label: "Penutup meyakinkan", control: "confident, convincing closing tone" },
      { role: "energy", label: "Semangat", control: "energetic, upbeat, enthusiastic" },
      { role: "relaxed", label: "Santai", control: "relaxed, friendly, conversational" },
    ],
    example: `[Hook] Modal Rp500.000 bisa jadi untung jutaan? Ini hitungan jualan es teh yang jarang dibahas.

[Hitungan] Harga jual Rp5.000 per cup. Modal per cup sekitar Rp2.000, jadi laba kotornya Rp3.000 per cup.

[Hitungan] Kalau sehari laku 100 cup, omzetnya Rp500.000 dan laba kotornya Rp300.000. Sebulan bisa Rp9.000.000 sebelum biaya lain.

[Penutup] Kuncinya bukan modal besar, tapi lokasi ramai dan rasa yang konsisten. Mulai kecil, hitung terus.`,
  },
  cerita: {
    label: "Cerita & Horor", lang: "id",
    defaultControl: "slow, tense, low-energy Indonesian storytelling, quiet and eerie",
    styles: [
      { role: "hook", label: "Pembuka tegang", control: "slow, tense opening, low quiet voice, building dread" },
      { role: "explanation", label: "Narasi pelan", control: "slow calm narration, soft voice, long pauses" },
      { role: "climax", label: "Klimaks", control: "tense and urgent, breathless, fear rising" },
      { role: "numbers", label: "Detail pelan & jelas", control: "very slow and clear, whispering details" },
      { role: "closing", label: "Penutup menggantung", control: "quiet, haunting closing, trailing off slowly" },
      { role: "relaxed", label: "Bisik dekat", control: "close whisper, intimate, very quiet" },
    ],
    example: `[Hook] Jam dua belas malam, dan suara ketukan itu datang lagi dari pintu belakang.

[Isi] Aku tinggal sendirian di rumah kontrakan itu. Semua pintu sudah kukunci. Tapi ketukannya tidak berhenti, tiga kali, selalu tiga kali, lalu diam.

[Isi] Malam ketiga, aku memberanikan diri mengintip dari celah jendela. Tidak ada siapa-siapa. Hanya bekas kaki basah di lantai teras, mengarah masuk, bukan keluar.

[Penutup] Sampai sekarang aku tidak tahu siapa yang mengetuk. Yang kutahu, sejak malam itu, aku tidak pernah tidur dengan lampu mati.`,
  },
  edukasi: {
    label: "Edukasi", lang: "id",
    defaultControl: "warm, clear, patient Indonesian teaching voice",
    styles: [
      { role: "hook", label: "Pembuka ramah", control: "warm friendly opening, inviting tone" },
      { role: "explanation", label: "Penjelasan sabar", control: "patient clear explanation, gentle pace" },
      { role: "numbers", label: "Contoh & angka, pelan", control: "slow and clear, emphasizing each number" },
      { role: "closing", label: "Penutup menyemangati", control: "encouraging warm closing" },
      { role: "energy", label: "Semangat", control: "cheerful, energetic, encouraging" },
      { role: "relaxed", label: "Santai", control: "relaxed, friendly, conversational" },
    ],
    example: `[Hook] Halo teman-teman, hari ini kita belajar penjumlahan dengan cara yang seru.

[Isi] Kalau kita punya 12 kelereng lalu ditambah 8 kelereng lagi, kita hitung pelan-pelan ya. Dua belas, tiga belas, sampai dua puluh.

[Hitungan] Jadi 12 ditambah 8 sama dengan 20. Gampang, kan? Coba sekarang 25 ditambah 15, jawabannya 40.

[Penutup] Hebat, kalian sudah bisa. Besok kita lanjut ke pengurangan, tetap semangat belajar.`,
  },
  english: {
    label: "English Narration", lang: "en",
    defaultControl: "clear neutral English narration, natural pace",
    styles: [
      { role: "hook", label: "Hook, curious & upbeat", control: "curious, slightly faster, engaging tone" },
      { role: "explanation", label: "Calm explanation", control: "calm, clear explanation, steady pace" },
      { role: "numbers", label: "Numbers, firm with pauses", control: "firm and clear, slight pauses around numbers" },
      { role: "closing", label: "Confident closing", control: "confident, convincing closing tone" },
      { role: "energy", label: "Energetic", control: "energetic, upbeat, enthusiastic" },
      { role: "relaxed", label: "Relaxed", control: "relaxed, friendly, conversational" },
    ],
    example: `[Hook] This old wheelbarrow was headed for the trash. Watch what it becomes.

[Isi] First, we clean the rust and give it a fresh coat of paint. Then we drill drainage holes in the bottom so the plants do not drown.

[Hitungan] The whole project costs under Rp150.000, and it holds 20 liters of soil, enough for six herb plants.

[Penutup] One afternoon, one rescued wheelbarrow, and a herb garden you can move anywhere.`,
  },
};

let profileKey = localStorage.getItem("narasuara-profile") || localStorage.getItem("suara-profile") || "umum";
if (!PROFILES[profileKey]) profileKey = "umum";
const profile = () => PROFILES[profileKey];

const profileSel = $("profile");
for (const [key, p] of Object.entries(PROFILES)) {
  const opt = document.createElement("option");
  opt.value = key; opt.textContent = p.label;
  profileSel.appendChild(opt);
}
profileSel.value = profileKey;
let engineKey = localStorage.getItem("narasuara-engine") || localStorage.getItem("suara-engine-v2") || "ane";
if (!["fast", "ane", "pytorch"].includes(engineKey)) engineKey = "ane";
function renderEngineSegmented() {
  document.querySelectorAll("#engine-segmented button").forEach((b) =>
    b.classList.toggle("active", b.dataset.engine === engineKey));
}
function updateEngineNote() {
  document.querySelectorAll(".first-note").forEach((el) => el.textContent =
    engineKey === "ane"
      ? "Engine Tercepat (ANE): generate lebih cepat dari durasi audio (±0,8×), model dimuat ±3 detik sekali."
      : engineKey === "fast"
        ? "Engine Cepat (Rust/Metal): generate ±1,5× durasi audio, tanpa muat model lama."
        : "Engine PyTorch: generate pertama memuat model ±1–2 menit; berikutnya lebih cepat.");
}
document.querySelectorAll("#engine-segmented button").forEach((btn) => {
  btn.addEventListener("click", () => {
    engineKey = btn.dataset.engine;
    localStorage.setItem("narasuara-engine", engineKey);
    renderEngineSegmented();
    updateEngineNote();
    refreshWorkerStatus();
  });
});
renderEngineSegmented();
updateEngineNote();

profileSel.addEventListener("change", () => {
  profileKey = profileSel.value;
  localStorage.setItem("narasuara-profile", profileKey);
  renderScenes(); // refresh style labels/controls + normalization language
});

// ---------------- Tabs ----------------
document.querySelectorAll(".tab").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".tab").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    for (const page of ["biasa", "naskah", "suara", "riwayat"]) {
      $("tab-" + page).hidden = page !== btn.dataset.tab;
    }
    const PAGE = {
      biasa: ["Teks Biasa", "Tulis teks, pilih suara dan gaya, lalu generate. ⌘+Enter untuk generate cepat."],
      naskah: ["Naskah Video", "Bagi naskah per scene — tiap scene bisa beda gaya dan beda suara."],
      suara: ["Kelola Suara", "Pustaka suara lokalmu. Clone hanya suara dengan izin pemiliknya."],
      riwayat: ["Riwayat", "Hasil generate terakhir, siap diputar ulang atau dibuka foldernya."],
    };
    const [t, sub] = PAGE[btn.dataset.tab] || PAGE.biasa;
    $("page-title").textContent = t;
    $("page-sub").textContent = sub;
    if (btn.dataset.tab === "riwayat") refreshHistory();
  });
});

// ---------------- Status / progress ----------------
let generating = false;
function setStatus(msg) {
  $("status-wrap").hidden = false;
  $("status").textContent = msg;
}
listen("worker-event", (e) => {
  const v = e.payload || {};
  if (v.type === "status" && v.msg) setStatus(v.msg);
  if (v.type === "progress") {
    let frac;
    if (v.scene && v.total_scenes) {
      frac = ((v.scene - 1) + (v.chunk - 1) / v.total) / v.total_scenes;
    } else {
      frac = (v.chunk - 1) / v.total;
    }
    $("bar-fill").style.width = `${Math.round(frac * 100)}%`;
  }
  if (v.type === "done") {
    $("bar-fill").style.width = "100%";
    setStatus(`Selesai — durasi audio ${v.duration_s} detik.`);
  }
});
function setGenerating(on) {
  generating = on;
  $("generate").disabled = on;
  $("generate-scenes").disabled = on;
  $("stop").hidden = !on;
  $("stop-scenes").hidden = !on;
  if (!on) updateEngineNote();
  refreshWorkerStatus();
}

// ---------------- Pustaka suara ----------------
let voices = [];
async function refreshVoices() {
  voices = await invoke("list_voices");
  const sel = $("voice-select");
  const prev = sel.value || localStorage.getItem("narasuara-voice") || localStorage.getItem("suara-voice") || "";
  sel.innerHTML = "";
  for (const v of voices) {
    const opt = document.createElement("option");
    opt.value = v.slug;
    opt.textContent = v.name + (v.is_default ? " (utama)" : "");
    sel.appendChild(opt);
  }
  sel.value = voices.some((v) => v.slug === prev) ? prev : (voices[0]?.slug || "");
  renderVoiceList();
  renderScenes();
}
const voiceBySlug = (slug) => voices.find((v) => v.slug === slug);
$("voice-select").addEventListener("change", (e) =>
  localStorage.setItem("narasuara-voice", e.target.value));

function renderVoiceList() {
  const ul = $("voice-list");
  ul.innerHTML = "";
  $("voices-empty").hidden = voices.length > 0;
  for (const v of voices) {
    const li = document.createElement("li");
    const info = document.createElement("div");
    info.className = "hist-info";
    const badges = [
      v.is_default ? '<span class="badge gold">Utama</span>' : "",
      v.transcript ? '<span class="badge">Ada transkrip</span>' : '<span class="badge dim">Tanpa transkrip</span>',
    ].join(" ");
    info.innerHTML = `<div class="hist-name"></div>
      <div class="hist-date">${v.duration_s ? v.duration_s.toFixed(1) + " detik · " : ""}${badges}</div>`;
    info.querySelector(".hist-name").textContent = v.name;
    li.appendChild(info);
    if (!v.is_default) {
      const del = document.createElement("button");
      del.className = "ghost danger-text";
      del.textContent = "Hapus";
      del.addEventListener("click", async () => {
        if (!confirm(`Hapus suara "${v.name}"? Folder suaranya akan dihapus permanen.`)) return;
        try {
          await invoke("delete_voice", { slug: v.slug });
          setStatus(`Suara "${v.name}" dihapus.`);
          await refreshVoices();
        } catch (err) { setStatus(String(err)); }
      });
      li.appendChild(del);
    }
    ul.appendChild(li);
  }
}

let pickedPath = null;
$("pick-file").addEventListener("click", async () => {
  const path = await invoke("pick_audio_file");
  if (path) {
    pickedPath = path;
    $("picked-name").textContent = path.split("/").pop();
  }
});
$("add-voice").addEventListener("click", async () => {
  const name = $("new-voice-name").value.trim();
  if (!name) { setStatus("Isi nama suara dulu."); return; }
  if (!pickedPath) { setStatus("Pilih file rekaman dulu."); return; }
  $("add-voice").disabled = true;
  setStatus("Mengonversi rekaman…");
  try {
    const res = await invoke("add_voice", {
      name,
      transcript: $("new-voice-transcript").value.trim() || null,
      sourcePath: pickedPath,
    });
    setStatus(`Suara "${res.name}" ditambahkan (${res.duration_s.toFixed(1)} detik).` +
      (res.warning ? " " + res.warning : ""));
    $("new-voice-name").value = "";
    $("new-voice-transcript").value = "";
    pickedPath = null;
    $("picked-name").textContent = "Belum ada file dipilih";
    await refreshVoices();
  } catch (err) {
    setStatus(String(err));
  } finally {
    $("add-voice").disabled = false;
  }
});

// ---------------- Teks Biasa ----------------
let mode = "clone";
const textEl = $("text");
function updateCount() {
  const n = textEl.value.length;
  $("count").textContent = `${n} karakter`;
  const sec = Math.round(n / 14);
  $("estimate").textContent = sec < 60
    ? `perkiraan durasi ±${sec} detik`
    : `perkiraan durasi ±${Math.floor(sec / 60)} mnt ${sec % 60} dtk`;
}
textEl.addEventListener("input", updateCount);
updateCount();

const CONTROL_UI = {
  clone: { label: "Gaya bicara (opsional)", ph: "mis. sedikit lebih cepat, nada ceria", show: true },
  ultimate: { label: "Gaya bicara (opsional)", ph: "mis. sedikit lebih cepat, nada ceria", show: true },
  design: { label: "Deskripsi suara", ph: "mis. suara pria Indonesia dewasa, hangat, tempo sedang", show: true },
};
document.querySelectorAll(".mode").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".mode").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    mode = btn.dataset.mode;
    $("control-label").textContent = CONTROL_UI[mode].label;
    $("control").placeholder = CONTROL_UI[mode].ph;
    $("voice-select").disabled = mode === "design";
  });
});

async function playPath(path, name, playerId = "player", wrapId = "result", nameId = "result-name") {
  const b64 = await invoke("read_audio_base64", { path });
  const player = $(playerId);
  player.src = `data:audio/wav;base64,${b64}`;
  $(wrapId).hidden = false;
  $(nameId).textContent = name || path.split("/").pop();
  player.play();
}

$("generate").addEventListener("click", async () => {
  if (generating) return;
  const text = textEl.value.trim();
  if (!text) { setStatus("Tulis dulu teks yang mau dibacakan."); textEl.focus(); return; }
  const voice = voiceBySlug($("voice-select").value);
  const control = $("control").value.trim() ||
    (mode === "clone" ? profile().defaultControl : "");
  setGenerating(true);
  $("bar-fill").style.width = "0";
  setStatus("Menyiapkan…");
  try {
    const res = await invoke("generate", {
      text, mode, control,
      refPath: mode === "design" ? null : (voice?.ref_path || null),
      promptText: mode === "ultimate" ? (voice?.transcript || null) : null,
      engine: engineKey,
    });
    await refreshHistory();
    await playPath(res.out);
  } catch (err) {
    setStatus(String(err));
    $("bar-fill").style.width = "0";
  } finally { setGenerating(false); }
});
const doStop = async () => { setStatus("Menghentikan…"); await invoke("stop"); };
$("stop").addEventListener("click", doStop);
$("stop-scenes").addEventListener("click", doStop);
$("open-folder").addEventListener("click", () => invoke("open_outputs_folder", { path: null }));

// ---------------- Naskah Video ----------------
let scenes = []; // {text, role, styleIdx, voiceSlug, custom, normalized, normDirty}
function styleForRole(role) {
  const styles = profile().styles;
  let idx = styles.findIndex((s) => s.role === role);
  if (idx < 0) idx = styles.findIndex((s) => s.role === "explanation");
  return Math.max(idx, 0);
}
$("example").addEventListener("click", () => {
  $("script").value = profile().example;
  splitScenes();
});
$("split").addEventListener("click", splitScenes);
function splitScenes() {
  const parsed = parseScenes($("script").value);
  if (!parsed.length) { setStatus("Naskahnya masih kosong."); return; }
  const defaultVoice = $("voice-select").value || voices[0]?.slug || "";
  scenes = parsed.map((s) => ({
    text: s.text, role: s.role, styleIdx: styleForRole(s.role),
    voiceSlug: defaultVoice, custom: "", normalized: "", normDirty: false,
  }));
  renderScenes();
  setStatus(`${scenes.length} scene siap. Atur gaya & suara tiap scene, lalu Generate Semua Scene.`);
}
$("normalize").addEventListener("change", renderScenes);

function renderScenes() {
  const wrap = $("scenes");
  wrap.innerHTML = "";
  $("scenes-empty").hidden = scenes.length > 0;
  $("naskah-actions").hidden = scenes.length === 0;
  const useNorm = $("normalize").checked;
  scenes.forEach((scene, i) => {
    if (!scene.normDirty) scene.normalized = normalizeNumbers(scene.text, profile().lang);
    // keep style valid for current profile
    if (scene.styleIdx >= profile().styles.length) scene.styleIdx = styleForRole(scene.role);
    const card = document.createElement("div");
    card.className = "scene-card";
    card.innerHTML = `
      <div class="scene-head">
        <span class="scene-title">Scene ${i + 1}</span>
        <select class="scene-style"></select>
        <select class="scene-voice" title="Suara scene ini"></select>
      </div>
      <textarea class="scene-text" rows="3"></textarea>
      <div class="norm-wrap" ${useNorm ? "" : "hidden"}>
        <label class="mini-label">Teks yang dibacakan (angka dinormalisasi, bisa diedit)</label>
        <textarea class="scene-norm" rows="2"></textarea>
      </div>
      <input class="scene-custom" type="text" placeholder="Gaya khusus (opsional, menimpa pilihan gaya di atas)" />`;
    const styleSel = card.querySelector(".scene-style");
    profile().styles.forEach((s, idx) => {
      const opt = document.createElement("option");
      opt.value = idx; opt.textContent = s.label;
      styleSel.appendChild(opt);
    });
    styleSel.value = scene.styleIdx;
    styleSel.addEventListener("change", () => scene.styleIdx = +styleSel.value);

    const voiceSel = card.querySelector(".scene-voice");
    for (const v of voices) {
      const opt = document.createElement("option");
      opt.value = v.slug; opt.textContent = v.name;
      voiceSel.appendChild(opt);
    }
    voiceSel.value = voices.some((v) => v.slug === scene.voiceSlug)
      ? scene.voiceSlug : (voices[0]?.slug || "");
    scene.voiceSlug = voiceSel.value;
    voiceSel.addEventListener("change", () => scene.voiceSlug = voiceSel.value);

    const textArea = card.querySelector(".scene-text");
    textArea.value = scene.text;
    const normArea = card.querySelector(".scene-norm");
    normArea.value = scene.normalized;
    textArea.addEventListener("input", () => {
      scene.text = textArea.value;
      if (!scene.normDirty) {
        scene.normalized = normalizeNumbers(scene.text, profile().lang);
        normArea.value = scene.normalized;
      }
    });
    normArea.addEventListener("input", () => {
      scene.normalized = normArea.value;
      scene.normDirty = true;
    });
    const custom = card.querySelector(".scene-custom");
    custom.value = scene.custom;
    custom.addEventListener("input", () => scene.custom = custom.value);
    wrap.appendChild(card);
  });
}

let lastNaskahDir = null;
$("generate-scenes").addEventListener("click", async () => {
  if (generating || !scenes.length) return;
  const useNorm = $("normalize").checked;
  const naskahMode = $("naskah-mode").value;
  const segments = scenes.map((scene) => {
    const voice = voiceBySlug(scene.voiceSlug);
    return {
      text: (useNorm ? scene.normalized : scene.text).trim(),
      control: scene.custom.trim() || profile().styles[scene.styleIdx].control,
      ref: voice?.ref_path || null,
      prompt_text: naskahMode === "ultimate" ? (voice?.transcript || null) : null,
    };
  });
  if (segments.some((s) => !s.text)) { setStatus("Ada scene yang kosong."); return; }
  setGenerating(true);
  $("bar-fill").style.width = "0";
  setStatus("Menyiapkan generate naskah…");
  try {
    const res = await invoke("generate_segments", { segments, mode: naskahMode, engine: engineKey });
    lastNaskahDir = res.out_dir;
    await refreshHistory();
    await playPath(res.out, res.out_dir.split("/").pop() + " / full.wav",
      "naskah-player", "naskah-result", "naskah-result-name");
    const plays = $("scene-plays");
    plays.innerHTML = "";
    (res.scenes || []).forEach((sc, i) => {
      const btn = document.createElement("button");
      btn.className = "ghost";
      btn.textContent = `▶ Scene ${i + 1} (${sc.duration_s} dtk)`;
      btn.addEventListener("click", () =>
        playPath(`${res.out_dir}/${sc.file}`, sc.file,
          "naskah-player", "naskah-result", "naskah-result-name"));
      plays.appendChild(btn);
    });
  } catch (err) {
    setStatus(String(err));
    $("bar-fill").style.width = "0";
  } finally { setGenerating(false); }
});
$("open-naskah-folder").addEventListener("click", () =>
  invoke("open_outputs_folder", { path: lastNaskahDir }));

// ---------------- Riwayat ----------------
async function refreshHistory() {
  const items = await invoke("list_outputs");
  const ul = $("history");
  ul.innerHTML = "";
  $("history-empty").hidden = items.length > 0;
  for (const it of items) {
    const li = document.createElement("li");
    const btn = document.createElement("button");
    btn.className = "play";
    btn.textContent = "▶";
    btn.title = "Putar";
    btn.addEventListener("click", () => playPath(it.path, it.name));
    const info = document.createElement("div");
    info.className = "hist-info";
    const d = new Date(it.modified_ms);
    const dateStr = d.toLocaleString("id-ID", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
    info.innerHTML = `<div class="hist-name"></div>
      <div class="hist-date">${dateStr} · ${(it.size / 1024).toFixed(0)} KB${it.dir ? ' · <span class="badge gold">Naskah</span>' : ""}</div>`;
    info.querySelector(".hist-name").textContent = it.name;
    li.append(btn, info);
    if (it.dir) {
      const open = document.createElement("button");
      open.className = "ghost";
      open.textContent = "Folder";
      open.addEventListener("click", () => invoke("open_outputs_folder", { path: it.dir }));
      li.appendChild(open);
    }
    ul.appendChild(li);
  }
}

// ---------------- Status worker & pintasan ----------------
const ENGINE_LABEL = { ane: "Tercepat · ANE", fast: "Cepat · Rust/Metal", pytorch: "Kualitas Maksimum · PyTorch" };
async function refreshWorkerStatus() {
  try {
    const st = await invoke("worker_status");
    const w = engineKey === "ane" ? st.ane : engineKey === "pytorch" ? st.pytorch : null;
    let text, cls;
    if (st.busy) { text = `Engine ${ENGINE_LABEL[engineKey]} · sedang generate…`; cls = "busy"; }
    else if (engineKey === "fast") { text = `Engine ${ENGINE_LABEL[engineKey]} · tanpa worker persisten, hemat RAM`; cls = "off"; }
    else if (w && w.running) {
      const mins = w.unload_in_secs != null ? Math.ceil(w.unload_in_secs / 60) : null;
      text = `Engine ${ENGINE_LABEL[engineKey]} · worker standby` +
        (mins != null ? ` · auto-unload ±${mins} menit lagi` : "");
      cls = "on";
    } else {
      text = `Engine ${ENGINE_LABEL[engineKey]} · worker mati, hemat RAM · generate berikutnya memuat model lagi`;
      cls = "off";
    }
    $("worker-status-text").textContent = text;
    $("worker-dot").className = "dot " + cls;
  } catch (_) { /* backend lama / belum siap */ }
}
refreshWorkerStatus();
setInterval(refreshWorkerStatus, 5000);
document.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key === "Enter" && !generating) {
    e.preventDefault();
    const naskahVisible = !$("tab-naskah").hidden;
    if (naskahVisible && scenes.length) $("generate-scenes").click();
    else if (!$("tab-biasa").hidden) $("generate").click();
  }
});

refreshVoices();
refreshHistory();
