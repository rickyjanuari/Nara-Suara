const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { normalizeNumbers, parseScenes, applyDictionary } = window.SuaraNormalize;

const $ = (id) => document.getElementById(id);
let dictionary = [];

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
    for (const page of ["biasa", "naskah", "suara", "antrean", "kamus", "riwayat", "pengaturan"]) {
      $("tab-" + page).hidden = page !== btn.dataset.tab;
    }
    const PAGE = {
      biasa: [t("nav_text"), t("page_text_sub")],
      naskah: [t("nav_script"), t("page_script_sub")],
      suara: [t("nav_voices"), t("page_voices_sub")],
      antrean: [t("nav_queue"), t("page_queue_sub")],
      kamus: [t("nav_dict"), t("page_dict_sub")],
      riwayat: [t("nav_history"), t("page_history_sub")],
      pengaturan: [t("nav_settings"), t("page_settings_sub")],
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
  const text = applyDictionary(textEl.value.trim(), dictionary);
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
    if (!scene.normDirty) scene.normalized = normalizeNumbers(applyDictionary(scene.text, dictionary), profile().lang);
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
        scene.normalized = normalizeNumbers(applyDictionary(scene.text, dictionary), profile().lang);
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
let lastNaskahMode = "clone";
let lastNaskahEngine = "ane";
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
    lastNaskahMode = naskahMode;
    lastNaskahEngine = engineKey;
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
      const regen = document.createElement("button");
      regen.className = "ghost";
      regen.textContent = `↻ ${t("regen_scene")} ${i + 1}`;
      regen.title = t("regen_scene_title");
      regen.addEventListener("click", () => regenerateScene(i));
      plays.appendChild(regen);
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
    const expMp3 = document.createElement("button");
    expMp3.className = "ghost"; expMp3.textContent = "MP3";
    expMp3.title = "Export MP3";
    expMp3.addEventListener("click", () => exportAudio(it.path, "mp3", false));
    const expLufs = document.createElement("button");
    expLufs.className = "ghost"; expLufs.textContent = "−16 LUFS";
    expLufs.title = "Export WAV ternormalisasi -16 LUFS";
    expLufs.addEventListener("click", () => exportAudio(it.path, "wav", true));
    li.append(expMp3, expLufs);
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

// ============================================================
// v0.3.0: i18n, kamus, template, profil custom, antrean,
// import/export, musik, rekam+transkrip, regenerate scene, API
// ============================================================

// ---------------- i18n ID/EN ----------------
const STRINGS = {
  id: {
    tagline: "Studio clone suara lokal untuk Mac", profile: "Profil Channel",
    local_note: "lokal, tanpa internet",
    nav_text: "Teks Biasa", nav_script: "Naskah Video", nav_voices: "Kelola Suara",
    nav_queue: "Antrean", nav_dict: "Kamus Pengucapan", nav_history: "Riwayat",
    nav_settings: "Pengaturan",
    page_text_sub: "Tulis teks, pilih suara dan gaya, lalu generate. ⌘+Enter untuk generate cepat.",
    page_script_sub: "Bagi naskah per scene — tiap scene bisa beda gaya dan beda suara.",
    page_voices_sub: "Pustaka suara lokalmu. Clone hanya suara dengan izin pemiliknya.",
    page_queue_sub: "Job generate berurutan, tersimpan, dengan notifikasi macOS.",
    page_dict_sub: "Kata yang sering salah dibaca, dibetulkan sekali untuk selamanya.",
    page_history_sub: "Hasil generate terakhir, siap diputar ulang atau dibuka foldernya.",
    page_settings_sub: "Bahasa, profil custom, dan API lokal untuk integrasi.",
    generate: "Generate suara", add_queue: "+ Antrean",
    use_template: "Pakai Template", import_script: "Import .txt/.md",
    split_scenes: "Bagi per Scene", example_script: "Contoh Naskah",
    generate_all: "Generate Semua Scene",
    scene_files_note: "File per-scene + subtitle naskah.srt sudah siap di folder hasil untuk editing video.",
    music_label: "Musik latar (ducking otomatis saat narasi bicara)",
    pick_music: "Pilih Musik…", no_music: "Belum ada musik dipilih",
    music_volume: "Volume musik", mix_music: "Campur Musik",
    pick_file: "Pilih File…", record: "● Rekam", auto_transcript: "Auto-transkrip",
    add_voice: "Tambah Suara",
    queue_note: "Job diproses berurutan satu per satu. Antrean tersimpan dan dilanjutkan otomatis setelah app dibuka lagi. Notifikasi macOS muncul tiap job selesai.",
    queue_empty_t: "Antrean kosong.",
    queue_empty_s: "Tambahkan job dari Teks Biasa atau Naskah Video dengan tombol “+ Antrean”.",
    queue_clear: "Bersihkan yang selesai",
    dict_note: "Kata/frasa di kiri akan dibacakan seperti tulisan di kanan, di semua mode dan profil. Cocok untuk nama, singkatan, dan istilah asing.",
    dict_word: "Kata / frasa", dict_spoken: "Dibacakan sebagai", dict_add: "Tambah ke Kamus",
    settings_lang: "Bahasa antarmuka", settings_profile: "Profil Channel custom",
    custom_profile_note: "Simpan gaya profil yang sedang aktif sebagai profil custom dengan nama sendiri, lalu ubah teks gayanya sesuai kebutuhan channel-mu.",
    custom_profile_name: "Nama profil custom", custom_profile_control: "Gaya bawaan (control)",
    save_profile: "Simpan Profil Custom", delete_profile: "Hapus Profil Custom Aktif",
    settings_api: "API lokal (Tayang Studio / otomasi)",
    api_note: "Server HTTP hanya di 127.0.0.1, mati secara bawaan. Aktifkan untuk integrasi Tayang Studio atau script lain. Semua endpoint kecuali /health butuh token.",
    regen_scene: "Generate Ulang Scene",
    regen_scene_title: "Generate ulang scene ini saja (versi lama disimpan sebagai .prev.wav)",
  },
  en: {
    tagline: "Local voice-cloning studio for Mac", profile: "Channel Profile",
    local_note: "local, no internet needed",
    nav_text: "Plain Text", nav_script: "Video Script", nav_voices: "Voices",
    nav_queue: "Queue", nav_dict: "Pronunciation Dictionary", nav_history: "History",
    nav_settings: "Settings",
    page_text_sub: "Write text, pick a voice and style, then generate. ⌘+Enter to generate.",
    page_script_sub: "Split a script into scenes — each scene can have its own style and voice.",
    page_voices_sub: "Your local voice library. Only clone voices with the owner's permission.",
    page_queue_sub: "Sequential generate jobs, persisted, with macOS notifications.",
    page_dict_sub: "Fix words that are often misread, once and for all.",
    page_history_sub: "Your latest results, ready to replay or open in Finder.",
    page_settings_sub: "Language, custom profiles, and the local API for integrations.",
    generate: "Generate voice", add_queue: "+ Queue",
    use_template: "Use Template", import_script: "Import .txt/.md",
    split_scenes: "Split into Scenes", example_script: "Example Script",
    generate_all: "Generate All Scenes",
    scene_files_note: "Per-scene files + naskah.srt subtitles are ready in the output folder for video editing.",
    music_label: "Background music (auto-ducking under narration)",
    pick_music: "Pick Music…", no_music: "No music selected",
    music_volume: "Music volume", mix_music: "Mix Music",
    pick_file: "Pick File…", record: "● Record", auto_transcript: "Auto-transcribe",
    add_voice: "Add Voice",
    queue_note: "Jobs run one by one. The queue is saved and resumes automatically when the app reopens. A macOS notification appears as each job finishes.",
    queue_empty_t: "Queue is empty.",
    queue_empty_s: "Add jobs from Plain Text or Video Script with the “+ Queue” button.",
    queue_clear: "Clear finished",
    dict_note: "The word/phrase on the left is spoken as written on the right, in every mode and profile. Great for names, abbreviations, and foreign terms.",
    dict_word: "Word / phrase", dict_spoken: "Spoken as", dict_add: "Add to Dictionary",
    settings_lang: "Interface language", settings_profile: "Custom Channel Profile",
    custom_profile_note: "Save the currently active profile styles as your own custom profile, then tweak the style text for your channel.",
    custom_profile_name: "Custom profile name", custom_profile_control: "Default style (control)",
    save_profile: "Save Custom Profile", delete_profile: "Delete Active Custom Profile",
    settings_api: "Local API (Tayang Studio / automation)",
    api_note: "HTTP server on 127.0.0.1 only, off by default. Enable it for Tayang Studio or other scripts. Every endpoint except /health needs the token.",
    regen_scene: "Regenerate Scene",
    regen_scene_title: "Regenerate only this scene (old version kept as .prev.wav)",
  },
};
let lang = localStorage.getItem("narasuara-lang") || "id";
if (!STRINGS[lang]) lang = "id";
function t(key) { return (STRINGS[lang] && STRINGS[lang][key]) || STRINGS.id[key] || key; }
function applyLang() {
  document.documentElement.lang = lang;
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    el.textContent = t(el.dataset.i18n);
  });
  document.querySelectorAll("#lang-segmented button").forEach((b) =>
    b.classList.toggle("active", b.dataset.lang === lang));
  const active = document.querySelector(".tab.active");
  if (active) active.click();
}
document.querySelectorAll("#lang-segmented button").forEach((btn) => {
  btn.addEventListener("click", () => {
    lang = btn.dataset.lang;
    localStorage.setItem("narasuara-lang", lang);
    applyLang();
  });
});

// ---------------- Kamus pengucapan ----------------
const DICT_SEED = [
  { word: "AI", spoken: "e ai" },
  { word: "YouTube", spoken: "yutub" },
  { word: "WhatsApp", spoken: "watsap" },
  { word: "online", spoken: "onlain" },
];
async function loadDictionary() {
  const saved = await invoke("store_get", { name: "dictionary" });
  dictionary = Array.isArray(saved) ? saved : DICT_SEED;
  if (!Array.isArray(saved)) await saveDictionary();
  renderDictionary();
  renderScenes();
}
async function saveDictionary() {
  await invoke("store_save", { name: "dictionary", data: dictionary });
}
function renderDictionary() {
  const ul = $("dict-list");
  ul.innerHTML = "";
  dictionary.forEach((e, i) => {
    const li = document.createElement("li");
    const info = document.createElement("div");
    info.className = "hist-info";
    info.innerHTML = `<div class="hist-name"></div><div class="hist-date"></div>`;
    info.querySelector(".hist-name").textContent = e.word;
    info.querySelector(".hist-date").textContent = "→ " + e.spoken;
    const del = document.createElement("button");
    del.className = "ghost danger-text";
    del.textContent = lang === "en" ? "Delete" : "Hapus";
    del.addEventListener("click", async () => {
      dictionary.splice(i, 1);
      await saveDictionary();
      renderDictionary();
      renderScenes();
    });
    li.append(info, del);
    ul.appendChild(li);
  });
}
$("dict-add").addEventListener("click", async () => {
  const word = $("dict-word").value.trim();
  const spoken = $("dict-spoken").value.trim();
  if (!word || !spoken) { setStatus(lang === "en" ? "Fill both fields." : "Isi kata dan cara bacanya."); return; }
  dictionary = dictionary.filter((e) => e.word.toLowerCase() !== word.toLowerCase());
  dictionary.push({ word, spoken });
  await saveDictionary();
  $("dict-word").value = ""; $("dict-spoken").value = "";
  renderDictionary(); renderScenes();
  setStatus(lang === "en" ? `Dictionary: “${word}” → “${spoken}”.` : `Kamus: “${word}” dibaca “${spoken}”.`);
});
$("dict-export").addEventListener("click", async () => {
  await invoke("store_save", { name: "dictionary", data: dictionary });
  setStatus(lang === "en"
    ? "Dictionary saved as dictionary.json in the data folder."
    : "Kamus tersimpan sebagai dictionary.json di folder data.");
  invoke("open_outputs_folder", { path: null });
});
$("dict-import").addEventListener("click", async () => {
  const path = await invoke("pick_file", { kind: "json" });
  if (!path) return;
  try {
    const text = await invoke("read_text_file", { path });
    const data = JSON.parse(text);
    if (!Array.isArray(data)) throw new Error("format");
    dictionary = data.filter((e) => e && e.word && e.spoken);
    await saveDictionary();
    renderDictionary(); renderScenes();
    setStatus(`${dictionary.length} ${lang === "en" ? "dictionary entries imported." : "entri kamus terimpor."}`);
  } catch (_) {
    setStatus(lang === "en" ? "Import failed: file must be a JSON array of {word, spoken}."
      : "Import gagal: file harus array JSON berisi {word, spoken}.");
  }
});

// ---------------- Template naskah + profil custom ----------------
const TEMPLATES = {
  "hook-isi-cta": { label: "Hook – Isi – CTA", text: `[Hook] Tulis kalimat pembuka yang membuat penonton berhenti scroll di sini.

[Isi] Jelaskan inti materinya di scene ini. Satu ide per scene, bahasa sederhana.

[Isi] Tambahkan contoh nyata atau bukti pendukung di scene ini.

[Penutup] Tutup dengan ajakan bertindak: follow, komentar, atau tonton video berikutnya.` },
  cerita: { label: "Cerita / Storytelling", text: `[Hook] Mulai dari momen paling menegangkan atau membingungkan.

[Isi] Ceritakan latar dan tokohnya pelan-pelan, bangun rasa penasaran.

[Isi] Naikkan konfliknya: masalah makin besar, pilihan makin sulit.

[Penutup] Akhiri dengan twist atau pelajaran yang menggantung di kepala penonton.` },
  edukasi: { label: "Edukasi / Tutorial", text: `[Hook] Halo, hari ini kita belajar topik baru dengan cara yang gampang.

[Isi] Langkah pertama dijelaskan di sini, pelan dan jelas.

[Hitungan] Beri contoh dengan angka supaya mudah diikuti.

[Penutup] Rangkum pelajarannya dan semangati penonton untuk mencoba.` },
  review: { label: "Review Produk", text: `[Hook] Produk ini katanya bisa menyelesaikan masalah yang sering kita alami. Beneran?

[Isi] Kesan pertama dan cara pakainya dijelaskan di scene ini.

[Hitungan] Sebutkan harga dan perbandingan nilainya dengan alternatif lain.

[Penutup] Kesimpulan jujur: untuk siapa produk ini cocok, dan untuk siapa tidak.` },
  berita: { label: "Berita / Info Cepat", text: `[Hook] Kabar terbaru hari ini, simak ringkasannya.

[Isi] Fakta utama pertama disampaikan singkat dan jelas.

[Isi] Fakta pendukung dan konteksnya di scene ini.

[Penutup] Itulah ringkasannya. Pantau terus untuk update berikutnya.` },
};
const templateSel = $("template-select");
for (const [key, tpl] of Object.entries(TEMPLATES)) {
  const opt = document.createElement("option");
  opt.value = key; opt.textContent = tpl.label;
  templateSel.appendChild(opt);
}
$("use-template").addEventListener("click", () => {
  const tpl = TEMPLATES[templateSel.value];
  if (!tpl) return;
  $("script").value = tpl.text;
  splitScenes();
});

let customProfiles = {};
async function loadCustomProfiles() {
  const saved = await invoke("store_get", { name: "profiles" });
  customProfiles = (saved && typeof saved === "object" && !Array.isArray(saved)) ? saved : {};
  for (const [key, p] of Object.entries(customProfiles)) {
    PROFILES[key] = p;
    if (!profileSel.querySelector(`option[value="${key}"]`)) {
      const opt = document.createElement("option");
      opt.value = key; opt.textContent = p.label;
      profileSel.appendChild(opt);
    }
  }
  if (PROFILES[profileKey]) profileSel.value = profileKey;
}
$("save-custom-profile").addEventListener("click", async () => {
  const name = $("custom-profile-name").value.trim();
  if (!name) { setStatus(lang === "en" ? "Name your custom profile." : "Beri nama profil custom dulu."); return; }
  const key = "custom-" + name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  const base = profile();
  customProfiles[key] = {
    label: name + " (custom)",
    lang: base.lang,
    defaultControl: $("custom-profile-control").value.trim() || base.defaultControl,
    styles: base.styles.map((s) => ({ ...s })),
    example: base.example,
  };
  await invoke("store_save", { name: "profiles", data: customProfiles });
  await loadCustomProfiles();
  profileKey = key;
  profileSel.value = key;
  localStorage.setItem("narasuara-profile", key);
  renderScenes();
  setStatus(lang === "en" ? `Custom profile “${name}” saved.` : `Profil custom “${name}” tersimpan.`);
});
$("delete-custom-profile").addEventListener("click", async () => {
  if (!customProfiles[profileKey]) {
    setStatus(lang === "en" ? "Active profile is built-in, cannot delete."
      : "Profil aktif adalah bawaan, tidak bisa dihapus.");
    return;
  }
  delete customProfiles[profileKey];
  delete PROFILES[profileKey];
  await invoke("store_save", { name: "profiles", data: customProfiles });
  profileSel.querySelector(`option[value="${profileKey}"]`)?.remove();
  profileKey = "umum";
  profileSel.value = "umum";
  localStorage.setItem("narasuara-profile", "umum");
  renderScenes();
  setStatus(lang === "en" ? "Custom profile deleted." : "Profil custom dihapus.");
});

// ---------------- Import naskah, export, musik ----------------
$("import-script").addEventListener("click", async () => {
  const path = await invoke("pick_file", { kind: "script" });
  if (!path) return;
  try {
    $("script").value = await invoke("read_text_file", { path });
    splitScenes();
  } catch (err) { setStatus(String(err)); }
});

async function exportAudio(path, format, loudnorm) {
  if (!path) { setStatus(lang === "en" ? "Generate something first." : "Generate dulu hasilnya."); return; }
  setStatus(lang === "en" ? "Exporting…" : "Mengexport…");
  try {
    const res = await invoke("export_audio", { path, format, loudnorm });
    setStatus(`Export selesai: ${res.out.split("/").pop()} (${res.duration_s.toFixed(1)} dtk)`);
    await refreshHistory();
  } catch (err) { setStatus(String(err)); }
}
$("export-naskah-mp3").addEventListener("click", () =>
  exportAudio(lastNaskahDir ? `${lastNaskahDir}/full.wav` : null, "mp3", false));
$("export-naskah-lufs").addEventListener("click", () =>
  exportAudio(lastNaskahDir ? `${lastNaskahDir}/full.wav` : null, "wav", true));

let musicPath = null;
$("pick-music").addEventListener("click", async () => {
  const path = await invoke("pick_file", { kind: "music" });
  if (path) {
    musicPath = path;
    $("music-name").textContent = path.split("/").pop();
  }
});
$("music-volume").addEventListener("input", (e) =>
  $("music-volume-val").textContent = e.target.value + "%");
$("mix-music").addEventListener("click", async () => {
  if (!lastNaskahDir) { setStatus(lang === "en" ? "Generate a script first." : "Generate naskah dulu."); return; }
  if (!musicPath) { setStatus(lang === "en" ? "Pick a music file first." : "Pilih file musik dulu."); return; }
  setStatus(lang === "en" ? "Mixing music with ducking…" : "Mencampur musik dengan ducking…");
  try {
    const res = await invoke("mix_music", {
      narration: `${lastNaskahDir}/full.wav`,
      music: musicPath,
      volume: $("music-volume").value / 100,
      fadeSecs: 2.0,
    });
    setStatus(`Musik tercampur: ${res.out.split("/").pop()} (${res.duration_s.toFixed(1)} dtk)`);
    await playPath(res.out, res.out.split("/").pop(),
      "naskah-player", "naskah-result", "naskah-result-name");
    await refreshHistory();
  } catch (err) { setStatus(String(err)); }
});

// ---------------- Regenerate per scene ----------------
async function regenerateScene(i) {
  if (generating || !lastNaskahDir || !scenes[i]) return;
  const scene = scenes[i];
  const useNorm = $("normalize").checked;
  const voice = voiceBySlug(scene.voiceSlug);
  const segment = {
    text: (useNorm ? scene.normalized : scene.text).trim(),
    control: scene.custom.trim() || profile().styles[scene.styleIdx].control,
    ref: voice?.ref_path || null,
    prompt_text: lastNaskahMode === "ultimate" ? (voice?.transcript || null) : null,
  };
  const sceneTexts = scenes.map((sc) => (useNorm ? sc.normalized : sc.text).trim());
  setGenerating(true);
  $("bar-fill").style.width = "0";
  setStatus(lang === "en" ? `Regenerating scene ${i + 1}…` : `Generate ulang scene ${i + 1}…`);
  try {
    const res = await invoke("regenerate_scene", {
      outDir: lastNaskahDir, sceneIndex: i, segment,
      mode: lastNaskahMode, engine: engineKey, sceneTexts,
    });
    setStatus(lang === "en"
      ? `Scene ${i + 1} regenerated. Old version kept as .prev.wav.`
      : `Scene ${i + 1} selesai di-generate ulang. Versi lama tersimpan sebagai .prev.wav.`);
    await playPath(`${res.out_dir}/scene-${String(i + 1).padStart(2, "0")}.wav`,
      `scene-${String(i + 1).padStart(2, "0")}.wav`,
      "naskah-player", "naskah-result", "naskah-result-name");
    await refreshHistory();
  } catch (err) {
    setStatus(String(err));
  } finally { setGenerating(false); }
}

// ---------------- Rekam suara + auto-transkrip ----------------
let recording = false;
let recordStarted = 0;
let recordTimer = null;
$("record-btn").addEventListener("click", async () => {
  if (!recording) {
    try {
      await invoke("start_recording");
      recording = true;
      recordStarted = Date.now();
      $("record-btn").textContent = lang === "en" ? "■ Stop" : "■ Berhenti";
      recordTimer = setInterval(() => {
        const s = Math.floor((Date.now() - recordStarted) / 1000);
        $("record-timer").textContent = `● ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
      }, 250);
      setStatus(lang === "en" ? "Recording… read 10–30 seconds in your natural voice."
        : "Merekam… bacakan 10–30 detik dengan suara naturalmu.");
    } catch (err) { setStatus(String(err)); }
  } else {
    clearInterval(recordTimer);
    $("record-timer").textContent = "";
    $("record-btn").textContent = t("record");
    recording = false;
    try {
      const res = await invoke("stop_recording");
      pickedPath = res.path;
      $("picked-name").textContent = res.path.split("/").pop() +
        ` (${res.duration_s.toFixed(1)} dtk)`;
      const player = $("record-player");
      const b64 = await invoke("read_audio_base64", { path: res.path }).catch(() => null);
      if (b64) {
        player.src = `data:audio/wav;base64,${b64}`;
        player.hidden = false;
      }
      setStatus(lang === "en"
        ? "Recording saved. Use Auto-transcribe, then Add Voice."
        : "Rekaman tersimpan. Klik Auto-transkrip, lalu Tambah Suara.");
    } catch (err) { setStatus(String(err)); }
  }
});
$("transcribe-btn").addEventListener("click", async () => {
  if (!pickedPath) {
    setStatus(lang === "en" ? "Pick or record a voice sample first."
      : "Pilih atau rekam sampel suara dulu.");
    return;
  }
  $("transcribe-btn").disabled = true;
  setStatus(lang === "en" ? "Transcribing locally (Whisper)…"
    : "Mentranskrip lokal (Whisper)…");
  try {
    const res = await invoke("transcribe_audio", { path: pickedPath });
    $("new-voice-transcript").value = res.text || "";
    setStatus(lang === "en" ? "Transcript filled — check it before adding the voice."
      : "Transkrip terisi — cek dulu sebelum tambah suara.");
  } catch (err) { setStatus(String(err)); }
  finally { $("transcribe-btn").disabled = false; }
});

// ---------------- Antrean batch ----------------
let queue = [];
let queueRunning = false;
async function loadQueue() {
  const saved = await invoke("store_get", { name: "queue" });
  queue = Array.isArray(saved) ? saved : [];
  // Job yang terputus di tengah (app ditutup) dikembalikan ke pending.
  let changed = false;
  for (const job of queue) {
    if (job.status === "running") { job.status = "pending"; changed = true; }
  }
  if (changed) await saveQueue();
  renderQueue();
  if (queue.some((j) => j.status === "pending")) processQueue();
}
async function saveQueue() {
  await invoke("store_save", { name: "queue", data: queue });
}
function renderQueue() {
  const ul = $("queue-list");
  ul.innerHTML = "";
  $("queue-empty").hidden = queue.length > 0;
  const pending = queue.filter((j) => j.status === "pending" || j.status === "running").length;
  $("queue-badge").hidden = pending === 0;
  $("queue-badge").textContent = pending;
  const STATUS = lang === "en"
    ? { pending: "Waiting", running: "Generating…", done: "Done", failed: "Failed" }
    : { pending: "Menunggu", running: "Sedang generate…", done: "Selesai", failed: "Gagal" };
  queue.forEach((job) => {
    const li = document.createElement("li");
    const info = document.createElement("div");
    info.className = "hist-info";
    info.innerHTML = `<div class="hist-name"></div><div class="hist-date"></div>`;
    info.querySelector(".hist-name").textContent = job.title;
    info.querySelector(".hist-date").textContent =
      `${STATUS[job.status] || job.status} · ${job.engine} · ${job.kind}` +
      (job.result ? ` · ${job.result.split("/").pop()}` : "") +
      (job.error ? ` · ${job.error}` : "");
    li.appendChild(info);
    if (job.status === "pending") {
      const cancel = document.createElement("button");
      cancel.className = "ghost danger-text";
      cancel.textContent = lang === "en" ? "Cancel" : "Batalkan";
      cancel.addEventListener("click", async () => {
        queue = queue.filter((j) => j.id !== job.id);
        await saveQueue(); renderQueue();
      });
      li.appendChild(cancel);
    }
    if (job.status === "done" && job.result) {
      const play = document.createElement("button");
      play.className = "play"; play.textContent = "▶";
      play.addEventListener("click", () => playPath(job.result, job.title));
      li.appendChild(play);
    }
    ul.appendChild(li);
  });
}
async function addToQueue(job) {
  job.id = Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
  job.status = "pending";
  queue.push(job);
  await saveQueue();
  renderQueue();
  setStatus(lang === "en" ? "Added to queue." : "Ditambahkan ke antrean.");
  processQueue();
}
async function processQueue() {
  if (queueRunning || generating) return;
  const job = queue.find((j) => j.status === "pending");
  if (!job) return;
  queueRunning = true;
  job.status = "running";
  await saveQueue(); renderQueue();
  setGenerating(true);
  try {
    let res;
    if (job.kind === "naskah") {
      res = await invoke("generate_segments", {
        segments: job.segments, mode: job.mode, engine: job.engine,
      });
      job.result = res.out;
      lastNaskahDir = res.out_dir;
    } else {
      res = await invoke("generate", {
        text: job.text, mode: job.mode, control: job.control,
        refPath: job.refPath, promptText: job.promptText, engine: job.engine,
      });
      job.result = res.out;
    }
    job.status = "done";
    job.error = null;
    invoke("notify", { title: "NaraSuara", msg: `Selesai: ${job.title}` });
  } catch (err) {
    job.status = "failed";
    job.error = String(err).slice(0, 120);
    invoke("notify", { title: "NaraSuara", msg: `Gagal: ${job.title}` });
  } finally {
    setGenerating(false);
    queueRunning = false;
    await saveQueue(); renderQueue();
    await refreshHistory();
    if (!queue.some((j) => j.status === "pending")) {
      invoke("notify", { title: "NaraSuara",
        msg: lang === "en" ? "All queue jobs finished." : "Semua antrean selesai." });
    }
    processQueue();
  }
}
$("queue-text").addEventListener("click", () => {
  const text = applyDictionary(textEl.value.trim(), dictionary);
  if (!text) { setStatus(lang === "en" ? "Write the text first." : "Tulis teksnya dulu."); return; }
  const voice = voiceBySlug($("voice-select").value);
  addToQueue({
    kind: "teks", title: text.slice(0, 60), text, mode,
    control: $("control").value.trim() || (mode === "clone" ? profile().defaultControl : ""),
    refPath: mode === "design" ? null : (voice?.ref_path || null),
    promptText: mode === "ultimate" ? (voice?.transcript || null) : null,
    engine: engineKey,
  });
});
$("queue-scenes").addEventListener("click", () => {
  if (!scenes.length) return;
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
  addToQueue({
    kind: "naskah",
    title: (lang === "en" ? "Script " : "Naskah ") + segments.length +
      (lang === "en" ? " scenes: " : " scene: ") + segments[0].text.slice(0, 40),
    segments, mode: naskahMode, engine: engineKey,
  });
});
$("queue-clear-done").addEventListener("click", async () => {
  queue = queue.filter((j) => j.status === "pending" || j.status === "running");
  await saveQueue(); renderQueue();
});

// ---------------- Pengaturan API ----------------
async function refreshApiStatus() {
  try {
    const st = await invoke("api_status");
    $("api-port").value = st.port;
    $("api-token").value = st.token;
    $("api-toggle").textContent = st.running
      ? (lang === "en" ? "Disable API" : "Matikan API")
      : (lang === "en" ? "Enable API" : "Aktifkan API");
    $("api-status").textContent = st.running
      ? `http://127.0.0.1:${st.port} · ${lang === "en" ? "running" : "berjalan"}`
      : (lang === "en" ? "API is off." : "API mati.");
    return st;
  } catch (_) { return null; }
}
$("api-toggle").addEventListener("click", async () => {
  const st = await refreshApiStatus();
  const enable = !(st && st.running);
  try {
    await invoke("api_set_enabled", {
      enabled: enable,
      port: parseInt($("api-port").value, 10) || 8790,
    });
    await refreshApiStatus();
  } catch (err) { setStatus(String(err)); }
});

// ---------------- Init fitur ----------------
applyLang();
loadDictionary();
loadCustomProfiles();
loadQueue();
refreshApiStatus();
