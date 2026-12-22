const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { normalizeNumbers, parseScenes, applyDictionary, parseCsv } = window.SuaraNormalize;
const { PROFILES, CONTROL_UI, ENGINE_LABEL, DICT_SEED, TEMPLATES } = window.NaraData;
const { STRINGS } = window.NaraI18n;


const $ = (id) => document.getElementById(id);
let dictionary = [];

// ---------------- Modal konfirmasi in-app ----------------
// window.confirm()/prompt() adalah no-op di WKWebView Tauri (tidak ada
// dialog plugin), jadi semua konfirmasi memakai modal ini. Bug lama:
// tombol Hapus suara terlihat tidak berfungsi karena confirm() selalu
// mengembalikan false tanpa menampilkan apa pun.
function modalDialog({ title, message, okLabel, danger = false, input = false, placeholder = "" }) {
  return new Promise((resolve) => {
    const en = (localStorage.getItem("narasuara-lang") || "id") === "en";
    const backdrop = $("modal-backdrop");
    $("modal-title").textContent = title || (en ? "Confirm" : "Konfirmasi");
    $("modal-message").textContent = message || "";
    const inputEl = $("modal-input");
    inputEl.hidden = !input;
    inputEl.value = "";
    inputEl.placeholder = placeholder;
    const okBtn = $("modal-ok");
    const cancelBtn = $("modal-cancel");
    okBtn.textContent = okLabel || (en ? "Yes, continue" : "Ya, lanjutkan");
    okBtn.className = danger ? "primary danger" : "primary";
    cancelBtn.textContent = en ? "Cancel" : "Batal";
    backdrop.hidden = false;
    (input ? inputEl : okBtn).focus();
    const done = (val) => {
      backdrop.hidden = true;
      okBtn.onclick = cancelBtn.onclick = backdrop.onclick = null;
      document.removeEventListener("keydown", onKey, true);
      resolve(val);
    };
    const onKey = (e) => {
      if (e.key === "Escape") { e.preventDefault(); done(input ? null : false); }
      if (e.key === "Enter" && !input) { e.preventDefault(); done(true); }
      if (e.key === "Enter" && input) { e.preventDefault(); done(inputEl.value); }
    };
    document.addEventListener("keydown", onKey, true);
    okBtn.onclick = () => done(input ? inputEl.value : true);
    cancelBtn.onclick = () => done(input ? null : false);
    backdrop.onclick = (e) => { if (e.target === backdrop) done(input ? null : false); };
  });
}
const confirmDialog = (message, opts = {}) => modalDialog({ message, ...opts });
const promptDialog = (message, placeholder = "") =>
  modalDialog({ message, input: true, placeholder, okLabel: "OK" });

// ---------------- Profil Channel ----------------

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
if (!["fast", "ane", "phonon", "mlx", "pytorch"].includes(engineKey)) engineKey = "ane";
function renderEngineSegmented() {
  document.querySelectorAll("#engine-segmented button").forEach((b) =>
    b.classList.toggle("active", b.dataset.engine === engineKey));
}
function updateEngineNote() {
  const isPhonon = engineKey === "phonon";
  document.querySelectorAll(".first-note").forEach((el) => el.textContent =
    engineKey === "ane"
      ? "Engine Tercepat (ANE): generate lebih cepat dari durasi audio (±0,8×), model dimuat ±3 detik sekali."
      : engineKey === "phonon"
        ? "Engine Phonon: ultra-cepat (~7 ms) khusus Bahasa Inggris — pilih suara dari katalog Phonon di atas (tanpa clone suara lokal)."
        : engineKey === "mlx"
          ? "Engine MLX: berjalan native di Apple Silicon GPU (ganti model di Pengaturan → Model Engine MLX)."
          : engineKey === "fast"
            ? "Engine Cepat (Rust/Metal): generate ±1,5× durasi audio, tanpa muat model lama."
            : "Engine PyTorch: kualitas maksimum + otomatis memuat LoRA suaramu; generate pertama ±1–2 menit.");
  if ($("local-voice-field")) $("local-voice-field").hidden = isPhonon;
  if ($("mode-field")) $("mode-field").hidden = isPhonon;
  if ($("control-wrap")) $("control-wrap").hidden = isPhonon;
  if ($("phonon-voice-field")) $("phonon-voice-field").hidden = !isPhonon;
  if (isPhonon) ensurePhononVoicesLoaded();
}

let phononVoicesLoaded = false;
async function ensurePhononVoicesLoaded() {
  if (phononVoicesLoaded) return;
  phononVoicesLoaded = true;
  const sel = $("phonon-voice-select");
  if (!sel) return;
  try {
    const list = await invoke("list_phonon_voices");
    const saved = localStorage.getItem("narasuara-phonon-voice") || "default";
    sel.innerHTML = '<option value="default">Default (bawaan Phonon)</option>';
    for (const v of list || []) {
      const o = document.createElement("option");
      o.value = v.name;
      const desc = (v.description || "").slice(0, 72);
      o.textContent = desc ? `${v.name} — ${desc}` : v.name;
      sel.appendChild(o);
    }
    sel.value = (list || []).some((v) => v.name === saved) ? saved : "default";
  } catch {
    phononVoicesLoaded = false;
  }
}
$("phonon-voice-select")?.addEventListener("change", async (e) => {
  const voice = e.target.value || "default";
  localStorage.setItem("narasuara-phonon-voice", voice);
  const s = (await invoke("store_load", { name: "settings" }).catch(() => ({}))) || {};
  s.phonon_voice = voice;
  await invoke("store_save", { name: "settings", data: s }).catch(() => {});
});
document.querySelectorAll("#engine-segmented button").forEach((btn) => {
  btn.addEventListener("click", () => {
    engineKey = btn.dataset.engine;
    localStorage.setItem("narasuara-engine", engineKey);
    renderEngineSegmented();
    updateEngineNote();
    updateCount();
    refreshWorkerStatus();
  });
});
renderEngineSegmented();
updateEngineNote();

function renderStyleChips() {
  const wrap = $("style-chips");
  if (!wrap) return;
  wrap.innerHTML = "";
  const cur = $("control").value.trim();
  for (const st of profile().styles || []) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chip" + (cur === st.control ? " active" : "");
    btn.textContent = st.label;
    btn.title = st.control;
    btn.addEventListener("click", () => {
      $("control").value = $("control").value.trim() === st.control ? "" : st.control;
      renderStyleChips();
    });
    wrap.appendChild(btn);
  }
}

profileSel.addEventListener("change", () => {
  profileKey = profileSel.value;
  localStorage.setItem("narasuara-profile", profileKey);
  renderStyleChips();
  renderScenes(); // refresh style labels/controls + normalization language
});
renderStyleChips();

// ---------------- Tabs ----------------
document.querySelectorAll(".tab").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".tab").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    for (const page of ["biasa", "naskah", "dialog", "suara", "antrean", "kamus", "riwayat", "pengaturan"]) {
      $("tab-" + page).hidden = page !== btn.dataset.tab;
    }
    const PAGE = {
      biasa: [t("nav_text"), t("page_text_sub")],
      naskah: [t("nav_script"), t("page_script_sub")],
      dialog: [t("nav_dialog"), t("page_dialog_sub")],
      suara: [t("nav_voices"), t("page_voices_sub")],
      antrean: [t("nav_queue"), t("page_queue_sub")],
      kamus: [t("nav_dict"), t("page_dict_sub")],
      riwayat: [t("nav_history"), t("page_history_sub")],
      pengaturan: [t("nav_settings"), t("page_settings_sub")],
    };
    const [title, sub] = PAGE[btn.dataset.tab] || PAGE.biasa;
    $("page-title").textContent = title;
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
  if (!on) {
    updateEngineNote();
    // Antrean yang ditambahkan saat generate manual berjalan harus lanjut.
    try { processQueue(); } catch { /* antrean belum termuat */ }
  }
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
  if (typeof renderDialog === "function") renderDialog();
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
      v.consent_note ? '<span class="badge">Izin tercatat</span>' : '<span class="badge dim">Izin belum dicatat</span>',
    ].join(" ");
    info.innerHTML = `<div class="hist-name"></div>
      <div class="hist-date">${v.duration_s ? v.duration_s.toFixed(1) + " detik · " : ""}${badges}</div>`;
    info.querySelector(".hist-name").textContent = v.name;
    const playBtn = document.createElement("button");
    playBtn.className = "play";
    playBtn.textContent = "▶";
    playBtn.title = "Dengar rekaman referensi";
    playBtn.addEventListener("click", () => playPath(v.ref_path, "Referensi: " + v.name));
    li.append(playBtn, info);
    const editBtn = document.createElement("button");
    editBtn.className = "ghost";
    editBtn.textContent = "Edit";
    editBtn.addEventListener("click", () => {
      const existing = li.querySelector(".voice-edit-form");
      if (existing) { existing.remove(); return; }
      const form = document.createElement("div");
      form.className = "voice-edit-form";
      form.innerHTML = `<input type="text" class="ve-name" placeholder="Nama suara" />
        <textarea class="ve-tr" rows="2" placeholder="Transkrip persis (untuk mode Ultimate)"></textarea>
        <input type="text" class="ve-owner" placeholder="Pemilik suara" />
        <input type="text" class="ve-consent" placeholder="Catatan izin (consent)" />
        <input type="text" class="ve-source" placeholder="Sumber rekaman" />
        <div class="actions"><button type="button" class="primary sm ve-save">Simpan</button>
        <button type="button" class="ghost ve-cancel">Batal</button></div>`;
      form.querySelector(".ve-name").value = v.name;
      form.querySelector(".ve-tr").value = v.transcript || "";
      form.querySelector(".ve-owner").value = v.owner || "";
      form.querySelector(".ve-consent").value = v.consent_note || "";
      form.querySelector(".ve-source").value = v.source || "";
      form.querySelector(".ve-cancel").addEventListener("click", () => form.remove());
      form.querySelector(".ve-save").addEventListener("click", async () => {
        try {
          await invoke("update_voice", {
            slug: v.slug,
            name: form.querySelector(".ve-name").value.trim(),
            transcript: form.querySelector(".ve-tr").value.trim() || null,
            owner: form.querySelector(".ve-owner").value,
            consentNote: form.querySelector(".ve-consent").value,
            source: form.querySelector(".ve-source").value,
          });
          setStatus(`Suara "${v.name}" diperbarui.`);
          await refreshVoices();
        } catch (err) { setStatus(String(err)); }
      });
      li.appendChild(form);
    });
    li.appendChild(editBtn);
    if (!v.is_default) {
      const del = document.createElement("button");
      del.className = "ghost danger-text";
      del.textContent = "Hapus";
      del.addEventListener("click", async () => {
        const okDel = await confirmDialog(
          t("delete_voice_msg").replace("{name}", v.name),
          { danger: true, okLabel: t("modal_delete") });
        if (!okDel) return;
        try {
          await invoke("delete_voice", { slug: v.slug });
          if (localStorage.getItem("narasuara-voice") === v.slug) {
            localStorage.removeItem("narasuara-voice");
          }
          setStatus(t("voice_deleted").replace("{name}", v.name));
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
      denoise: $("voice-denoise")?.checked ?? true,
      owner: $("new-voice-owner")?.value.trim() || null,
      consentNote: $("new-voice-consent")?.value.trim() || null,
      source: $("new-voice-source")?.value.trim() || null,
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
const ENGINE_RTF = { ane: 0.8, phonon: 0.1, mlx: 0.7, fast: 1.5, pytorch: 13.0 };
const ENGINE_SHORT = { ane: "ANE", phonon: "Phonon", mlx: "MLX", fast: "Metal", pytorch: "PyTorch" };
function updateCount() {
  const n = textEl.value.length;
  $("count").textContent = `${n} karakter`;
  const sec = Math.round(n / 14);
  const durStr = sec < 60 ? `±${sec} dtk` : `±${Math.floor(sec / 60)} mnt ${sec % 60} dtk`;
  const proc = Math.round(sec * (ENGINE_RTF[engineKey] || 1));
  const procStr = proc < 60 ? `±${proc} dtk` : `±${Math.floor(proc / 60)} mnt ${proc % 60} dtk`;
  $("estimate").textContent = sec > 0
    ? `durasi ${durStr} · proses ${procStr} (${ENGINE_SHORT[engineKey] || engineKey})`
    : `durasi ±0 dtk`;
}
textEl.addEventListener("input", updateCount);
updateCount();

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

let lastPlayedPath = null;
async function drawWaveformFromBase64(b64) {
  const canvas = $("waveform");
  if (!canvas) return;
  try {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const ac = new (window.AudioContext || window.webkitAudioContext)();
    const buf = await ac.decodeAudioData(bytes.buffer);
    const data = buf.getChannelData(0);
    ac.close();

    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 600;
    const h = 44;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const ctx = canvas.getContext("2d");
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, w, h);

    const bars = Math.max(40, Math.floor(w / 4));
    const step = Math.max(1, Math.floor(data.length / bars));
    ctx.fillStyle = "#d99b38";
    for (let i = 0; i < bars; i++) {
      let peak = 0;
      const start = i * step;
      for (let j = 0; j < step && start + j < data.length; j++) {
        const v = Math.abs(data[start + j]);
        if (v > peak) peak = v;
      }
      const bh = Math.max(2, peak * (h - 8));
      ctx.fillRect(i * 4 + 1, (h - bh) / 2, 2.5, bh);
    }
  } catch { /* ignore waveform decode errors */ }
}

async function playPath(path, name, playerId = "player", wrapId = "result", nameId = "result-name") {
  if (playerId === "player") lastPlayedPath = path;
  const b64 = await invoke("read_audio_base64", { path });
  const player = $(playerId);
  player.src = `data:audio/wav;base64,${b64}`;
  $(wrapId).hidden = false;
  $(nameId).textContent = name || path.split("/").pop();
  if (playerId === "player") drawWaveformFromBase64(b64);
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
$("open-folder").addEventListener("click", () => invoke("open_outputs_folder", { path: lastPlayedPath || null }));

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
  const matchSpeaker = (sp) => {
    if (!sp) return defaultVoice;
    const q = sp.toLowerCase();
    const hit = voices.find((v) =>
      v.name.toLowerCase() === q || v.slug.toLowerCase() === q || v.name.toLowerCase().includes(q));
    return hit ? hit.slug : defaultVoice;
  };
  scenes = parsed.map((s) => ({
    text: s.text, role: s.role, styleIdx: styleForRole(s.role),
    voiceSlug: matchSpeaker(s.speaker), custom: "", normalized: "", normDirty: false,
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
    try {
      projectsData = await invoke("script_version_save", {
        text: $("script").value, projectId: $("naskah-project")?.value || null });
      renderProjectControls();
      const pid = $("naskah-project")?.value || "";
      if (pid) {
        projectsData = await invoke("project_assign",
          { outputName: res.out_dir.split("/").pop(), projectId: pid });
      }
    } catch { /* versi/proyek bersifat tambahan */ }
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
let projectsData = { projects: [], assignments: {}, versions: [] };
async function refreshHistory() {
  projectsData = (await invoke("store_get", { name: "projects" })) || projectsData;
  if (!projectsData.projects) projectsData = { projects: [], assignments: {}, versions: [] };
  const filterVal = $("history-project-filter")?.value || "";
  let items = await invoke("list_outputs");
  if (filterVal === "__none__") {
    items = items.filter((it) => !projectsData.assignments[it.name]);
  } else if (filterVal) {
    items = items.filter((it) => projectsData.assignments[it.name] === filterVal);
  }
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
    const karaoke = document.createElement("button");
    karaoke.className = "ghost"; karaoke.textContent = "Karaoke";
    karaoke.title = "Buat karaoke.ass + karaoke-words.srt (timestamp per kata)";
    karaoke.addEventListener("click", async () => {
      setStatus("Membuat karaoke per kata (mlx-whisper)…");
      try {
        const r = await invoke("karaoke_export", { path: it.path, wordsPerLine: 4 });
        setStatus(`Karaoke selesai: ${r.words} kata → karaoke.ass + karaoke-words.srt`);
      } catch (err) { setStatus(String(err)); }
    });
    li.append(karaoke);
    if (it.dir) {
      const tl = document.createElement("button");
      tl.className = "ghost"; tl.textContent = "Timeline";
      tl.title = "Export timeline.fcpxml + markers.csv";
      tl.addEventListener("click", async () => {
        try {
          const r = await invoke("timeline_export", { dir: it.dir });
          setStatus(`Timeline selesai: ${r.scenes} scene → timeline.fcpxml + markers.csv`);
        } catch (err) { setStatus(String(err)); }
      });
      li.append(tl);
    }
    const projSel = document.createElement("select");
    projSel.title = "Proyek/channel hasil ini";
    projSel.innerHTML = '<option value="">Tanpa Proyek</option>' +
      projectsData.projects.map((pr) => `<option value="${pr.id}"></option>`).join("");
    [...projSel.options].forEach((o, i) => {
      if (i > 0) o.textContent = projectsData.projects[i - 1].name;
    });
    projSel.value = projectsData.assignments[it.name] || "";
    projSel.addEventListener("change", async () => {
      projectsData = await invoke("project_assign",
        { outputName: it.name, projectId: projSel.value });
      setStatus("Proyek hasil diperbarui.");
    });
    li.append(projSel);
    const open = document.createElement("button");
    open.className = "ghost";
    open.textContent = it.dir ? "Folder" : "Finder";
    open.title = "Tampilkan di Finder";
    open.addEventListener("click", () => invoke("open_outputs_folder", { path: it.dir || it.path }));
    const del = document.createElement("button");
    del.className = "ghost danger-text";
    del.textContent = "Hapus";
    del.title = "Hapus file hasil ini";
    del.addEventListener("click", async () => {
      const okDel = await confirmDialog(
        t("delete_output_msg").replace("{name}", it.name),
        { danger: true, okLabel: t("modal_delete") });
      if (!okDel) return;
      try {
        await invoke("delete_output", { path: it.dir || it.path });
        await refreshHistory();
      } catch (err) {
        setStatus("Gagal menghapus: " + err);
      }
    });
    li.append(open, del);
    ul.appendChild(li);
  }
}

// ---------------- Status worker & pintasan ----------------
async function refreshWorkerStatus() {
  try {
    const st = await invoke("worker_status");
    const w = engineKey === "ane" ? st.ane : engineKey === "phonon" ? st.phonon : engineKey === "mlx" ? st.mlx : engineKey === "pytorch" ? st.pytorch : null;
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
    const anyRunning = Boolean((st.ane && st.ane.running) || (st.phonon && st.phonon.running) || (st.mlx && st.mlx.running) || (st.pytorch && st.pytorch.running));
    $("unload-ram").hidden = !anyRunning || Boolean(st.busy);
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

async function exportAudio(path, format, loudnorm, preset = null) {
  if (!path) { setStatus(lang === "en" ? "Generate something first." : "Generate dulu hasilnya."); return; }
  setStatus(lang === "en" ? "Exporting…" : "Mengexport…");
  try {
    const res = await invoke("export_audio", { path, format, loudnorm, preset });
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
$("mic-settings-btn").addEventListener("click", () =>
  invoke("open_mic_settings").catch((err) => setStatus(String(err))));
$("record-btn").addEventListener("click", async () => {
  if (!recording) {
    try {
      const perm = await invoke("mic_permission_status").catch(() => "unknown");
      if (perm === "denied" || perm === "restricted") {
        $("mic-settings-btn").hidden = false;
        setStatus(t("mic_denied"));
        return;
      }
      await invoke("start_recording");
      $("mic-settings-btn").hidden = true;
      recording = true;
      recordStarted = Date.now();
      $("record-btn").textContent = lang === "en" ? "■ Stop" : "■ Berhenti";
      recordTimer = setInterval(() => {
        const s = Math.floor((Date.now() - recordStarted) / 1000);
        $("record-timer").textContent = `● ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
      }, 250);
      setStatus(lang === "en" ? "Recording… read 10–30 seconds in your natural voice."
        : "Merekam… bacakan 10–30 detik dengan suara naturalmu.");
    } catch (err) {
      if (/ditolak|denied|Mikrofon/i.test(String(err))) $("mic-settings-btn").hidden = false;
      setStatus(String(err));
    }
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
    } catch (err) {
      if (/ditolak|denied|bisu/i.test(String(err))) $("mic-settings-btn").hidden = false;
      setStatus(String(err));
    }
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
let queueRetryUntil = 0;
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
  if (Date.now() < queueRetryUntil) {
    setTimeout(processQueue, queueRetryUntil - Date.now() + 100);
    return;
  }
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
    // Balapan dengan generate lain (mis. watch folder saat app baru dibuka):
    // kembalikan ke antrean dan coba lagi, jangan gagal permanen.
    if (String(err).includes("Masih ada proses generate") && (job.retries || 0) < 12) {
      job.retries = (job.retries || 0) + 1;
      job.status = "pending";
      job.error = null;
      queueRetryUntil = Date.now() + 5000;
      setTimeout(processQueue, 5100);
      return;
    }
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

// ---------------- Drag & drop file (.txt/.md & audio) ----------------
const scriptBox = $("script");
scriptBox.addEventListener("dragover", (e) => {
  e.preventDefault();
  scriptBox.closest(".composer")?.classList.add("drop-active");
});
scriptBox.addEventListener("dragleave", () => {
  scriptBox.closest(".composer")?.classList.remove("drop-active");
});
scriptBox.addEventListener("drop", async (e) => {
  e.preventDefault();
  scriptBox.closest(".composer")?.classList.remove("drop-active");
  const file = e.dataTransfer?.files?.[0];
  if (!file || !/\.(txt|md)$/i.test(file.name)) return;
  scriptBox.value = await file.text();
  splitScenes();
  setStatus(`Naskah dimuat dari ${file.name}.`);
});

listen("tauri://drag-drop", async (e) => {
  const paths = e.payload?.paths || [];
  if (!paths.length) return;
  const p = paths[0];
  if (/\.(txt|md)$/i.test(p)) {
    try {
      const txt = await invoke("read_text_file", { path: p });
      $("script").value = txt;
      document.querySelector('.tab[data-tab="naskah"]')?.click();
      splitScenes();
      setStatus(`Naskah dimuat dari ${p.split("/").pop()}.`);
    } catch (err) {
      setStatus("Gagal memuat naskah: " + err);
    }
  } else if (/\.(wav|mp3|m4a|flac|ogg)$/i.test(p)) {
    pickedPath = p;
    $("picked-name").textContent = p.split("/").pop();
    document.querySelector('.tab[data-tab="suara"]')?.click();
    setStatus(`Rekaman referensi dipilih: ${p.split("/").pop()}.`);
  }
});

// ---------------- Tes 1 Kalimat, Post-Process FX, & Search ----------------
$("preview-sentence").addEventListener("click", async () => {
  if (generating) return;
  const raw = textEl.value.trim();
  if (!raw) { setStatus("Tulis dulu teks yang mau dites."); textEl.focus(); return; }
  const first = (raw.match(/^.+?[.!?…](?=\s|$)/s)?.[0] || raw.slice(0, 140)).trim();
  const text = applyDictionary(first, dictionary);
  const voice = voiceBySlug($("voice-select").value);
  setGenerating(true);
  $("bar-fill").style.width = "0";
  setStatus("Tes cepat 1 kalimat…");
  try {
    const res = await invoke("generate", {
      text, mode, control: $("control").value.trim(),
      refPath: mode === "design" ? null : (voice?.ref_path || null),
      promptText: mode === "ultimate" ? (voice?.transcript || null) : null,
      engine: engineKey,
    });
    await refreshHistory();
    await playPath(res.out, "Tes: " + res.out.split("/").pop());
    setStatus(`Tes selesai (${res.duration_s} detik).`);
    $("bar-fill").style.width = "100%";
  } catch (err) {
    setStatus("Gagal tes: " + err);
  } finally {
    setGenerating(false);
    refreshWorkerStatus();
  }
});

$("fx-speed").addEventListener("input", () => {
  $("fx-speed-val").textContent = parseFloat($("fx-speed").value).toFixed(2) + "×";
});
$("fx-apply").addEventListener("click", async () => {
  if (!lastPlayedPath) { setStatus("Belum ada audio yang diputar."); return; }
  const speed = parseFloat($("fx-speed").value);
  const trimSilence = $("fx-trim").checked;
  const studioEq = $("fx-studio")?.checked ?? false;
  setStatus("Memproses audio (kecepatan / EQ / potong hening)…");
  try {
    const res = await invoke("process_audio", {
      path: lastPlayedPath, speed, trimSilence, loudnorm: true, studioEq,
    });
    await refreshHistory();
    await playPath(res.out, res.out.split("/").pop());
    setStatus(`Audio diproses (${res.duration_s.toFixed(1)} detik): ${res.out.split("/").pop()}`);
  } catch (err) {
    setStatus("Gagal memproses audio: " + err);
  }
});

$("fx-video")?.addEventListener("click", async () => {
  if (!lastPlayedPath) { setStatus("Belum ada audio yang diputar."); return; }
  const btn = $("fx-video");
  btn.disabled = true;
  btn.textContent = "Merender MP4…";
  setStatus("Membuat karaoke + merender video MP4 9:16 (Shorts/Reels)…");
  try {
    const res = await invoke("export_karaoke_video", { path: lastPlayedPath });
    setStatus(`Video MP4 siap: ${res.out.split("/").pop()}`);
    await invoke("open_outputs_folder", { path: res.out });
  } catch (err) {
    setStatus("Gagal render video MP4: " + err);
  } finally {
    btn.disabled = false;
    btn.textContent = "Video MP4 (Shorts)";
  }
});

$("history-search").addEventListener("input", () => {
  const q = $("history-search").value.trim().toLowerCase();
  document.querySelectorAll("#history li").forEach((li) => {
    li.hidden = q ? !li.textContent.toLowerCase().includes(q) : false;
  });
});
$("dict-search").addEventListener("input", () => {
  const q = $("dict-search").value.trim().toLowerCase();
  document.querySelectorAll("#dict-list li").forEach((li) => {
    li.hidden = q ? !li.textContent.toLowerCase().includes(q) : false;
  });
});

// ---------------- Kualitas & Naturalness ----------------
function updateQualityLabels() {
  $("cfg-value-val").textContent = parseFloat($("cfg-value").value).toFixed(1);
  $("infer-steps-val").textContent = $("infer-steps").value;
  $("chunk-pause-val").textContent = parseFloat($("chunk-pause").value).toFixed(2) + " dtk";
}
async function loadQualitySettings() {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  $("cfg-value").value = s.cfg_value ?? 1.7;
  $("infer-steps").value = s.steps ?? 20;
  $("chunk-pause").value = s.pause_s ?? 0.30;
  if ($("mlx-model-select")) {
    $("mlx-model-select").value = s.mlx_model || "mlx-community/chatterbox-turbo-fp16";
  }
  if ($("lora-enabled")) $("lora-enabled").checked = s.lora_enabled !== false;
  if ($("lora-select")) {
    const loras = await invoke("list_loras").catch(() => []);
    const sel = $("lora-select");
    sel.innerHTML = "";
    if (!loras.length) {
      sel.innerHTML = '<option value="">(belum ada LoRA di ~/voxcpm-ricky/lora/)</option>';
    } else {
      for (const name of loras) {
        const o = document.createElement("option");
        o.value = name;
        o.textContent = name === "default" ? "LoRA Utama (~/voxcpm-ricky/lora)" : name;
        sel.appendChild(o);
      }
      if (s.lora_name && loras.includes(s.lora_name)) sel.value = s.lora_name;
    }
  }
  updateQualityLabels();
}
["cfg-value", "infer-steps", "chunk-pause"].forEach((id) =>
  $(id).addEventListener("input", updateQualityLabels));
$("save-quality").addEventListener("click", async () => {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  s.cfg_value = parseFloat($("cfg-value").value);
  s.steps = parseInt($("infer-steps").value, 10);
  s.pause_s = parseFloat($("chunk-pause").value);
  if ($("mlx-model-select")) s.mlx_model = $("mlx-model-select").value;
  if ($("lora-enabled")) s.lora_enabled = $("lora-enabled").checked;
  if ($("lora-select")) s.lora_name = $("lora-select").value || "default";
  await invoke("store_save", { name: "settings", data: s });
  $("quality-status").textContent = "Tersimpan.";
  setTimeout(() => { $("quality-status").textContent = ""; }, 2500);
});
$("reset-quality").addEventListener("click", async () => {
  $("cfg-value").value = 1.7;
  $("infer-steps").value = 20;
  $("chunk-pause").value = 0.30;
  updateQualityLabels();
  $("save-quality").click();
});

// ---------------- Bebaskan RAM, Waveform Seek, Auto-Save, Shortcuts ----------------
$("unload-ram").addEventListener("click", async () => {
  try {
    const freed = await invoke("unload_workers");
    setStatus(freed ? "Worker dimatikan — RAM dibebaskan." : "Tidak ada worker yang aktif.");
    refreshWorkerStatus();
  } catch (err) {
    setStatus(String(err));
  }
});

$("waveform").addEventListener("click", (e) => {
  const player = $("player");
  if (!player.duration || !isFinite(player.duration)) return;
  const rect = e.currentTarget.getBoundingClientRect();
  const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
  player.currentTime = ratio * player.duration;
});

// Auto-save draft text & script
const savedText = localStorage.getItem("narasuara-draft-text");
if (savedText && !textEl.value) { textEl.value = savedText; updateCount(); }
textEl.addEventListener("input", () => localStorage.setItem("narasuara-draft-text", textEl.value));

const savedScript = localStorage.getItem("narasuara-draft-script");
if (savedScript && !$("script").value) { $("script").value = savedScript; }
$("script").addEventListener("input", () => localStorage.setItem("narasuara-draft-script", $("script").value));

// Keyboard shortcuts: Cmd+1..7, Space (play/pause), Esc (stop)
const TAB_ORDER = ["biasa", "naskah", "dialog", "antrean", "riwayat", "suara", "kamus", "pengaturan"];
document.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key >= "1" && e.key <= "8") {
    const tab = TAB_ORDER[parseInt(e.key, 10) - 1];
    if (tab) {
      e.preventDefault();
      document.querySelector(`.tab[data-tab="${tab}"]`)?.click();
    }
    return;
  }
  if (e.key === "Escape" && generating) {
    e.preventDefault();
    if (!$("stop").hidden) $("stop").click();
    else if (!$("stop-scenes").hidden) $("stop-scenes").click();
    return;
  }
  const tag = document.activeElement?.tagName;
  if (e.code === "Space" && !["INPUT", "TEXTAREA", "SELECT", "BUTTON"].includes(tag)) {
    const player = $("player");
    if (player.src && !$("result").hidden) {
      e.preventDefault();
      if (player.paused) player.play(); else player.pause();
    }
  }
});

// ---------------- Backup & Restore ----------------
$("backup-export").addEventListener("click", async () => {
  const [settings, dict, profiles] = await Promise.all([
    invoke("store_get", { name: "settings" }),
    invoke("store_get", { name: "dictionary" }),
    invoke("store_get", { name: "profiles" }),
  ]);
  const safeSettings = { ...(settings || {}) };
  delete safeSettings.api_token; // token API tidak ikut backup
  const bundle = { version: "0.6.2", exported_at: new Date().toISOString(), settings: safeSettings, dictionary: dict, profiles };
  const blob = new Blob([JSON.stringify(bundle, null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `narasuara-backup-${new Date().toISOString().slice(0, 10)}.json`;
  a.click();
  $("backup-status").textContent = "Backup diunduh.";
  setTimeout(() => { $("backup-status").textContent = ""; }, 2500);
});

$("backup-import").addEventListener("click", async () => {
  try {
    const path = await invoke("pick_file", { kind: "json" });
    if (!path) return;
    const raw = await invoke("read_text_file", { path });
    const data = JSON.parse(raw);
    if (data.settings) {
      const cur = (await invoke("store_get", { name: "settings" })) || {};
      const merged = { ...data.settings };
      if (cur.api_token) merged.api_token = cur.api_token; // token lokal dipertahankan
      await invoke("store_save", { name: "settings", data: merged });
    }
    if (data.dictionary) await invoke("store_save", { name: "dictionary", data: data.dictionary });
    if (data.profiles) await invoke("store_save", { name: "profiles", data: data.profiles });
    await Promise.all([loadDictionary(), loadCustomProfiles(), loadQualitySettings()]);
    $("backup-status").textContent = "Backup berhasil dipulihkan.";
    setTimeout(() => { $("backup-status").textContent = ""; }, 3000);
  } catch (err) {
    $("backup-status").textContent = "Gagal import backup: " + err;
  }
});

// ---------------- Cek Bacaan (Preview normalisasi + kamus) ----------------
function refreshNormPreview() {
  const box = $("norm-preview");
  if (!box || box.hidden) return;
  const raw = textEl.value.trim();
  if (!raw) {
    box.innerHTML = "<strong>Pratinjau bacaan</strong>Tulis teks dulu di atas.";
    return;
  }
  const finalTxt = normalizeNumbers(applyDictionary(raw, dictionary), profile().lang);
  box.innerHTML = "<strong>Pratinjau bacaan (setelah kamus &amp; normalisasi angka)</strong><span></span>";
  box.querySelector("span").textContent = finalTxt;
}
$("preview-norm").addEventListener("click", () => {
  const box = $("norm-preview");
  box.hidden = !box.hidden;
  refreshNormPreview();
});
textEl.addEventListener("input", refreshNormPreview);

// ---------------- Dialog Multi-Suara ----------------
let dialogLines = [];
let dialogSpeakers = [];
function saveDialogDraft() {
  localStorage.setItem("narasuara-draft-dialog", JSON.stringify(dialogLines));
}
function populateDialogSpeakers() {
  const wrap = $("dlg-speakers");
  if (!wrap) return;
  if (dialogSpeakers.length < 2) {
    dialogSpeakers = [voices[0]?.slug || "", voices[1]?.slug || voices[0]?.slug || ""];
  }
  wrap.innerHTML = "";
  dialogSpeakers.forEach((slug, idx) => {
    const box = document.createElement("div");
    box.className = "field";
    const head = document.createElement("div");
    head.className = "file-row";
    head.style.marginTop = "0";
    head.innerHTML = `<label class="mini-label inline">Speaker ${idx + 1}</label>`;
    if (dialogSpeakers.length > 2) {
      const rm = document.createElement("button");
      rm.type = "button";
      rm.className = "ghost danger-text";
      rm.textContent = "×";
      rm.style.marginLeft = "auto";
      rm.addEventListener("click", () => {
        dialogSpeakers.splice(idx, 1);
        populateDialogSpeakers();
      });
      head.appendChild(rm);
    }
    const sel = document.createElement("select");
    sel.className = "full";
    for (const v of voices) {
      const o = document.createElement("option");
      o.value = v.slug; o.textContent = v.name;
      sel.appendChild(o);
    }
    if (slug && voices.some((v) => v.slug === slug)) sel.value = slug;
    else if (voices[idx % Math.max(1, voices.length)]) {
      dialogSpeakers[idx] = voices[idx % voices.length].slug;
      sel.value = dialogSpeakers[idx];
    }
    sel.addEventListener("change", () => { dialogSpeakers[idx] = sel.value; });
    box.append(head, sel);
    wrap.appendChild(box);
  });
}
$("dlg-add-speaker").addEventListener("click", () => {
  const next = voices[dialogSpeakers.length % Math.max(1, voices.length)]?.slug || "";
  dialogSpeakers.push(next);
  populateDialogSpeakers();
});
function nextDialogVoice() {
  if (!dialogSpeakers.length) return voices[0]?.slug || "";
  return dialogSpeakers[dialogLines.length % dialogSpeakers.length] || voices[0]?.slug || "";
}
function renderDialog() {
  populateDialogSpeakers();
  const wrap = $("dialog-lines");
  wrap.innerHTML = "";
  $("dialog-empty").hidden = dialogLines.length > 0;
  $("dialog-actions").hidden = dialogLines.length === 0;
  dialogLines.forEach((line, i) => {
    const card = document.createElement("div");
    card.className = "scene-card";
    card.innerHTML = `<div class="scene-head">
      <span class="scene-title">Baris ${i + 1}</span>
      <select class="dlg-voice" aria-label="Pembicara"></select>
      <input type="text" class="dlg-control" placeholder="Gaya bicara (opsional)" />
      <button type="button" class="ghost dlg-up" title="Naik">↑</button>
      <button type="button" class="ghost dlg-down" title="Turun">↓</button>
      <button type="button" class="ghost danger-text dlg-del" title="Hapus">×</button>
    </div>
    <textarea class="dlg-text" rows="2" placeholder="Tulis ucapan pembicara di sini…"></textarea>`;
    const vsel = card.querySelector(".dlg-voice");
    for (const v of voices) {
      const o = document.createElement("option");
      o.value = v.slug;
      o.textContent = v.name;
      vsel.appendChild(o);
    }
    if (line.voiceSlug && voices.some((v) => v.slug === line.voiceSlug)) vsel.value = line.voiceSlug;
    else if (voices[0]) { line.voiceSlug = voices[0].slug; vsel.value = line.voiceSlug; }
    vsel.addEventListener("change", () => { line.voiceSlug = vsel.value; saveDialogDraft(); });

    const ctrl = card.querySelector(".dlg-control");
    ctrl.value = line.control || "";
    ctrl.addEventListener("input", () => { line.control = ctrl.value; saveDialogDraft(); });

    const ta = card.querySelector(".dlg-text");
    ta.value = line.text || "";
    ta.addEventListener("input", () => { line.text = ta.value; saveDialogDraft(); });

    card.querySelector(".dlg-up").disabled = i === 0;
    card.querySelector(".dlg-down").disabled = i === dialogLines.length - 1;
    card.querySelector(".dlg-up").addEventListener("click", () => {
      [dialogLines[i - 1], dialogLines[i]] = [dialogLines[i], dialogLines[i - 1]];
      saveDialogDraft(); renderDialog();
    });
    card.querySelector(".dlg-down").addEventListener("click", () => {
      [dialogLines[i], dialogLines[i + 1]] = [dialogLines[i + 1], dialogLines[i]];
      saveDialogDraft(); renderDialog();
    });
    card.querySelector(".dlg-del").addEventListener("click", () => {
      dialogLines.splice(i, 1);
      saveDialogDraft(); renderDialog();
    });
    wrap.appendChild(card);
  });
}

$("dialog-add").addEventListener("click", () => {
  dialogLines.push({ voiceSlug: nextDialogVoice(), text: "", control: "" });
  saveDialogDraft();
  renderDialog();
  const areas = $("dialog-lines").querySelectorAll("textarea");
  areas[areas.length - 1]?.focus();
});

$("dialog-example").addEventListener("click", () => {
  const v1 = dialogSpeakers[0] || voices[0]?.slug || "";
  const v2 = dialogSpeakers[1] || voices[1]?.slug || v1;
  dialogLines = [
    { voiceSlug: v1, text: "Eh, kamu tahu nggak kenapa banyak orang gagal mulai usaha?", control: "curious, conversational" },
    { voiceSlug: v2, text: "Karena nggak punya modal besar ya?", control: "casual, questioning" },
    { voiceSlug: v1, text: "Bukan cuma soal modal. Kebanyakan nunggu semuanya sempurna dulu, padahal bisa mulai dari Rp500.000.", control: "calm, clear explanation" },
    { voiceSlug: v2, text: "Bener juga sih. Yang penting jalan dulu, baru diperbaiki sambil jalan.", control: "warm, agreeing" },
  ];
  saveDialogDraft();
  renderDialog();
});

$("dialog-clear").addEventListener("click", () => {
  dialogLines = [];
  saveDialogDraft();
  renderDialog();
});

function buildDialogSegments() {
  const useNorm = $("dialog-normalize").checked;
  const dMode = $("dialog-mode").value;
  return dialogLines.map((line) => {
    const voice = voiceBySlug(line.voiceSlug);
    const raw = applyDictionary((line.text || "").trim(), dictionary);
    const text = useNorm ? normalizeNumbers(raw, profile().lang) : raw;
    return {
      text,
      control: dMode === "ultimate" ? "" : (line.control || "").trim(),
      ref: voice?.ref_path || null,
      prompt_text: dMode === "ultimate" ? (voice?.transcript || null) : null,
    };
  });
}

$("generate-dialog").addEventListener("click", async () => {
  if (generating || !dialogLines.length) return;
  const dMode = $("dialog-mode").value;
  const segments = buildDialogSegments();
  if (segments.some((s) => !s.text)) { setStatus("Ada baris dialog yang masih kosong."); return; }
  setGenerating(true);
  $("stop-dialog").hidden = false;
  $("bar-fill").style.width = "0";
  setStatus("Menyiapkan generate dialog…");
  try {
    const res = await invoke("generate_segments", { segments, mode: dMode, engine: engineKey });
    await refreshHistory();
    await playPath(res.out, res.out_dir.split("/").pop() + " / full.wav");
    setStatus(`Dialog selesai (${res.duration_s} detik, ${segments.length} baris).`);
    $("bar-fill").style.width = "100%";
  } catch (err) {
    setStatus("Gagal generate dialog: " + err);
  } finally {
    $("stop-dialog").hidden = true;
    setGenerating(false);
    refreshWorkerStatus();
  }
});

$("stop-dialog").addEventListener("click", async () => {
  await invoke("stop");
});

$("queue-dialog").addEventListener("click", async () => {
  if (!dialogLines.length) return;
  const dMode = $("dialog-mode").value;
  const segments = buildDialogSegments();
  if (segments.some((s) => !s.text)) { setStatus("Ada baris dialog yang masih kosong."); return; }
  await addToQueue({
    kind: "segments",
    label: `Dialog (${segments.length} baris)`,
    mode: dMode,
    engine: engineKey,
    segments,
  });
});

try {
  const savedDlg = JSON.parse(localStorage.getItem("narasuara-draft-dialog") || "[]");
  if (Array.isArray(savedDlg) && savedDlg.length) dialogLines = savedDlg;
} catch { /* ignore */ }

// ---------------- AI Poles Teks (CLI: agy/gemini/claude/codex/ollama) ----------------
const CLOUD_AI_PROVIDERS = ["agy", "gemini", "claude", "codex"];
// Persetujuan sekali sebelum teks pertama dikirim ke provider cloud.
// Ollama lokal tidak butuh persetujuan. Return false = batalkan.
async function ensureCloudConsent(providerOverride) {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  const provider = providerOverride || s.ai_cli || "agy";
  if (!CLOUD_AI_PROVIDERS.includes(provider)) return true;
  if (s.ai_cloud_consent === true) return true;
  const ok = await confirmDialog(t("cloud_consent").replace("{provider}", provider));
  if (!ok) { setStatus(t("cloud_consent_cancelled")); return false; }
  s.ai_cloud_consent = true;
  await invoke("store_save", { name: "settings", data: s });
  return true;
}
async function refreshAiModels(provider, preferred) {
  const sel = $("ai-cli-model");
  sel.innerHTML = "<option>Memuat model…</option>";
  try {
    const models = await invoke("list_ai_models", { provider });
    sel.innerHTML = "";
    for (const m of models) {
      const o = document.createElement("option");
      o.value = m;
      o.textContent = m === "default" ? "Default (otomatis)" : m;
      sel.appendChild(o);
    }
    if (preferred && models.includes(preferred)) sel.value = preferred;
  } catch {
    sel.innerHTML = '<option value="default">Default (otomatis)</option>';
  }
}
async function loadAiCliSettings() {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  const prov = s.ai_cli || "agy";
  $("ai-cli-select").value = prov;
  await refreshAiModels(prov, s.ai_model || "default");
}
$("ai-cli-select").addEventListener("change", () => {
  refreshAiModels($("ai-cli-select").value);
});
$("save-ai-cli").addEventListener("click", async () => {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  s.ai_cli = $("ai-cli-select").value;
  s.ai_model = $("ai-cli-model").value || "default";
  await invoke("store_save", { name: "settings", data: s });
  $("ai-cli-status").textContent = `Tersimpan (${s.ai_cli} · ${s.ai_model}).`;
  setTimeout(() => { $("ai-cli-status").textContent = ""; }, 2500);
});
$("test-ai-cli").addEventListener("click", async () => {
  const btn = $("test-ai-cli");
  const provider = $("ai-cli-select").value;
  const model = $("ai-cli-model").value || "default";
  if (!(await ensureCloudConsent(provider))) return;
  btn.disabled = true;
  $("ai-cli-status").textContent = `Mengetes ${provider}…`;
  try {
    const out = await invoke("polish_text_cli", {
      text: "Halo, ini tes koneksi singkat.",
      lang: "id",
      provider,
      model,
    });
    $("ai-cli-status").textContent = `Terhubung (${provider}): "${out.slice(0, 60)}"`;
  } catch (err) {
    $("ai-cli-status").textContent = String(err);
  } finally {
    btn.disabled = false;
  }
});

$("polish-btn").addEventListener("click", async () => {
  const raw = textEl.value.trim();
  if (!raw) { setStatus("Tulis dulu teks yang ingin dipoles."); textEl.focus(); return; }
  if (!(await ensureCloudConsent())) return;
  const btn = $("polish-btn");
  const targetLang = $("polish-lang").value;
  btn.disabled = true;
  btn.textContent = "Memoles…";
  setStatus(`Memoles teks ke ${$("polish-lang").selectedOptions[0].textContent} via AI CLI…`);
  try {
    const polished = await invoke("polish_text_cli", { text: raw, lang: targetLang });
    textEl.value = polished;
    localStorage.setItem("narasuara-draft-text", polished);
    updateCount();
    refreshNormPreview();
    if (!["id", "sunda", "jawa"].includes(targetLang) && mode === "ultimate") {
      document.querySelector('.mode[data-mode="clone"]')?.click();
      setStatus("Teks selesai dipoles (mode otomatis pindah ke Clone agar aksen bahasa asing fasih).");
    } else {
      setStatus("Teks selesai dipoles oleh AI CLI. Siap di-generate.");
    }
  } catch (err) {
    setStatus(String(err));
  } finally {
    btn.disabled = false;
    btn.textContent = "Poles Teks (AI)";
  }
});

// ---------------- Poles Naskah (AI), Buat Dialog (AI), Salin Path ----------------
$("naskah-polish-btn").addEventListener("click", async () => {
  const raw = $("script").value.trim();
  if (!raw) { setStatus("Tempel naskah dulu sebelum dipoles."); $("script").focus(); return; }
  if (!(await ensureCloudConsent())) return;
  const btn = $("naskah-polish-btn");
  const targetLang = $("naskah-polish-lang").value;
  btn.disabled = true;
  btn.textContent = "Memoles…";
  setStatus("Memoles naskah video via AI CLI…");
  try {
    const polished = await invoke("polish_text_cli", { text: raw, lang: targetLang });
    $("script").value = polished;
    localStorage.setItem("narasuara-draft-script", polished);
    if (scenes.length) splitScenes();
    setStatus("Naskah video selesai dipoles oleh AI CLI.");
  } catch (err) {
    setStatus(String(err));
  } finally {
    btn.disabled = false;
    btn.textContent = "Poles Naskah (AI)";
  }
});

$("dialog-ai-gen").addEventListener("click", async () => {
  const topic = $("dialog-topic").value.trim();
  if (!topic) { setStatus("Tulis topik dialog dulu."); $("dialog-topic").focus(); return; }
  const btn = $("dialog-ai-gen");
  const lang = $("dialog-ai-lang").value;
  const spNames = dialogSpeakers.map((slug, idx) => voiceBySlug(slug)?.name || `Speaker ${idx + 1}`);
  if (!(await ensureCloudConsent())) return;
  btn.disabled = true;
  btn.textContent = "Membuat…";
  setStatus("Menyusun skrip dialog via AI CLI…");
  try {
    const items = await invoke("generate_dialog_cli", { topic, speakers: spNames, lines: 6, lang });
    dialogLines = items.map((it, idx) => {
      const spIdx = spNames.findIndex((n) => n.toLowerCase() === (it.speaker || "").toLowerCase());
      const slug = spIdx >= 0
        ? dialogSpeakers[spIdx]
        : dialogSpeakers[idx % Math.max(1, dialogSpeakers.length)] || voices[0]?.slug || "";
      return { voiceSlug: slug, text: it.text, control: "" };
    });
    saveDialogDraft();
    renderDialog();
    setStatus(`Dialog AI selesai (${dialogLines.length} baris). Siap di-generate.`);
  } catch (err) {
    setStatus(String(err));
  } finally {
    btn.disabled = false;
    btn.textContent = "Buat Dialog (AI)";
  }
});

$("copy-path").addEventListener("click", async () => {
  if (!lastPlayedPath) return;
  try {
    await navigator.clipboard.writeText(lastPlayedPath);
    const btn = $("copy-path");
    btn.textContent = "Tersalin!";
    setTimeout(() => { btn.textContent = "Salin Path"; }, 1800);
  } catch { setStatus("Gagal menyalin path."); }
});

// ---------------- A/B Compare & Intro/Outro ----------------
$("ab-test")?.addEventListener("click", async () => {
  if (generating) return;
  const raw = textEl.value.trim();
  if (!raw) { setStatus("Tulis dulu 1 kalimat untuk dibandingkan A/B."); textEl.focus(); return; }
  const first = (raw.match(/^.+?[.!?…](?=\s|$)/s)?.[0] || raw.slice(0, 120)).trim();
  const text = applyDictionary(first, dictionary);
  const voice = voiceBySlug($("voice-select").value);
  const engA = engineKey;
  const engB = engA === "ane" ? "fast" : "ane";
  setGenerating(true);
  $("bar-fill").style.width = "10%";
  setStatus(`A/B Test: generate Take A (${ENGINE_SHORT[engA] || engA})…`);
  try {
    const common = {
      text, mode, control: $("control").value.trim(),
      refPath: mode === "design" ? null : (voice?.ref_path || null),
      promptText: mode === "ultimate" ? (voice?.transcript || null) : null,
    };
    const resA = await invoke("generate", { ...common, engine: engA });
    $("bar-fill").style.width = "55%";
    setStatus(`A/B Test: generate Take B (${ENGINE_SHORT[engB] || engB})…`);
    const resB = await invoke("generate", { ...common, engine: engB });
    const [b64A, b64B] = await Promise.all([
      invoke("read_audio_base64", { path: resA.out }),
      invoke("read_audio_base64", { path: resB.out }),
    ]);
    $("ab-label-a").textContent = `Take A · ${ENGINE_SHORT[engA] || engA} (${resA.duration_s} dtk)`;
    $("ab-label-b").textContent = `Take B · ${ENGINE_SHORT[engB] || engB} (${resB.duration_s} dtk)`;
    $("ab-player-a").src = `data:audio/wav;base64,${b64A}`;
    $("ab-player-b").src = `data:audio/wav;base64,${b64B}`;
    $("ab-result").hidden = false;
    $("bar-fill").style.width = "100%";
    setStatus("A/B Test selesai — bandingkan Take A dan Take B di bawah.");
    await refreshHistory();
  } catch (err) {
    setStatus("Gagal A/B Test: " + err);
  } finally {
    setGenerating(false);
    refreshWorkerStatus();
  }
});

let introPath = null;
let outroPath = null;
$("pick-intro")?.addEventListener("click", async () => {
  const p = await invoke("pick_audio_file");
  if (p) { introPath = p; $("intro-name").textContent = p.split("/").pop(); }
});
$("pick-outro")?.addEventListener("click", async () => {
  const p = await invoke("pick_audio_file");
  if (p) { outroPath = p; $("outro-name").textContent = p.split("/").pop(); }
});
$("concat-io")?.addEventListener("click", async () => {
  if (!lastNaskahDir) { setStatus("Generate naskah dulu sebelum gabung intro/outro."); return; }
  setStatus("Menggabungkan intro / outro…");
  try {
    const res = await invoke("concat_intro_outro", {
      path: `${lastNaskahDir}/full.wav`, intro: introPath, outro: outroPath,
    });
    await playPath(res.out, res.out.split("/").pop(), "naskah-player", "naskah-result", "naskah-result-name");
    await refreshHistory();
    setStatus(`Intro/outro digabung (${res.duration_s.toFixed(1)} dtk): ${res.out.split("/").pop()}`);
  } catch (err) {
    setStatus(String(err));
  }
});

// ---------------- Init fitur ----------------
applyLang();
loadDictionary();
loadCustomProfiles();
loadQualitySettings();
loadAiCliSettings();
loadQueue();
refreshApiStatus();

// ---------------- v0.6.0: proyek, versi, CSV, watch, model, update ----------------
function renderProjectControls() {
  const opts = '<option value="">Tanpa Proyek</option>' +
    projectsData.projects.map((pr) => `<option value="${pr.id}"></option>`).join("");
  for (const id of ["naskah-project", "history-project-filter"]) {
    const sel = $(id);
    if (!sel) continue;
    const cur = sel.value;
    sel.innerHTML = id === "history-project-filter"
      ? '<option value="">Semua Proyek</option><option value="__none__">Tanpa Proyek</option>' +
        projectsData.projects.map((pr) => `<option value="${pr.id}"></option>`).join("")
      : opts;
    [...sel.options].forEach((o) => {
      const pr = projectsData.projects.find((x) => x.id === o.value);
      if (pr) o.textContent = pr.name;
    });
    sel.value = cur;
  }
  const vsel = $("script-versions");
  if (vsel) {
    vsel.innerHTML = '<option value="">Versi naskah…</option>' +
      [...projectsData.versions].reverse().map((v) =>
        `<option value="${v.id}"></option>`).join("");
    [...vsel.options].forEach((o) => {
      const v = projectsData.versions.find((x) => x.id === o.value);
      if (v) o.textContent = `${v.at} · ${v.text.slice(0, 40)}…`;
    });
  }
}
async function loadProjects() {
  projectsData = (await invoke("store_get", { name: "projects" })) || projectsData;
  if (!projectsData.projects) projectsData = { projects: [], assignments: {}, versions: [] };
  renderProjectControls();
}
$("project-new")?.addEventListener("click", async () => {
  const name = await promptDialog(lang === "en" ? "Project/channel name:" : "Nama proyek/channel:");
  if (!name?.trim()) return;
  projectsData = await invoke("project_create", { name: name.trim() });
  renderProjectControls();
  const pr = projectsData.projects[projectsData.projects.length - 1];
  if (pr) $("naskah-project").value = pr.id;
  setStatus(`Proyek "${name.trim()}" dibuat.`);
});
$("script-version-restore")?.addEventListener("click", () => {
  const v = projectsData.versions.find((x) => x.id === $("script-versions").value);
  if (!v) { setStatus("Pilih versi naskah dulu."); return; }
  $("script").value = v.text;
  localStorage.setItem("narasuara-draft-script", v.text);
  setStatus(`Versi ${v.at} dipulihkan. Klik "Bagi per Scene" untuk lanjut.`);
});
$("history-project-filter")?.addEventListener("change", refreshHistory);

// Batch CSV -> antrean
$("queue-import-csv")?.addEventListener("click", async () => {
  const path = await invoke("pick_file", { kind: "csv" });
  if (!path) return;
  try {
    const text = await invoke("read_text_file", { path });
    const { jobs, errors } = parseCsv(text);
    if (!jobs.length) {
      $("csv-status").textContent = errors.join(" ") || "Tidak ada job valid.";
      return;
    }
    const unknown = jobs.filter((j) => j.suara && !voiceBySlug(j.suara));
    const preview = jobs.slice(0, 5)
      .map((j) => `• ${j.judul} (${j.teks.length} kar${j.suara ? ", " + j.suara : ""})`)
      .join("\n");
    const warn = [
      errors.length ? `\nPeringatan:\n${errors.join("\n")}` : "",
      unknown.length ? `\nSuara tidak dikenal (pakai utama): ${unknown.map((j) => j.suara).join(", ")}` : "",
    ].join("");
    if (!(await confirmDialog(`Import ${jobs.length} job ke antrean?\n\n${preview}${jobs.length > 5 ? "\n…" : ""}${warn}`))) return;
    for (const j of jobs) {
      const voice = voiceBySlug(j.suara) || voices.find((v) => v.is_default) || voices[0];
      await addToQueue({
        kind: "teks", title: j.judul,
        text: applyDictionary(j.teks, dictionary),
        control: j.gaya || "", refPath: voice?.ref_path || null,
        promptText: null, mode: "clone", engine: engineKey,
      });
    }
    $("csv-status").textContent = `${jobs.length} job masuk antrean.`;
  } catch (err) { setStatus(String(err)); }
});

// Karaoke / timeline / preset dari hasil naskah
$("karaoke-naskah")?.addEventListener("click", async () => {
  if (!lastNaskahDir) { setStatus("Generate naskah dulu."); return; }
  setStatus("Membuat karaoke per kata (mlx-whisper)…");
  try {
    const r = await invoke("karaoke_export",
      { path: `${lastNaskahDir}/full.wav`, wordsPerLine: 4 });
    setStatus(`Karaoke selesai: ${r.words} kata → karaoke.ass + karaoke-words.srt`);
  } catch (err) { setStatus(String(err)); }
});
$("timeline-naskah")?.addEventListener("click", async () => {
  if (!lastNaskahDir) { setStatus("Generate naskah dulu."); return; }
  try {
    const r = await invoke("timeline_export", { dir: lastNaskahDir });
    setStatus(`Timeline selesai: ${r.scenes} scene → timeline.fcpxml + markers.csv`);
  } catch (err) { setStatus(String(err)); }
});
$("export-naskah-preset")?.addEventListener("click", () =>
  exportAudio(lastNaskahDir ? `${lastNaskahDir}/full.wav` : null, "wav", false,
    $("loudness-preset").value));

// Pengaturan: watch folder, model manager, update checker
async function loadV06Settings() {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  if ($("watch-enabled")) $("watch-enabled").checked = !!s.watch_enabled;
  if ($("watch-dir")) $("watch-dir").value = s.watch_dir || "";
  if ($("update-repo")) $("update-repo").value = s.update_repo || "rickyjanuari/Nara-Suara";
}
$("watch-save")?.addEventListener("click", async () => {
  const s = (await invoke("store_get", { name: "settings" })) || {};
  s.watch_enabled = $("watch-enabled").checked;
  s.watch_dir = $("watch-dir").value.trim();
  await invoke("store_save", { name: "settings", data: s });
  $("watch-status").textContent = s.watch_enabled
    ? "Watch folder aktif." : "Watch folder nonaktif.";
});
const fmtBytes = (n) => n >= 1e9 ? (n / 1e9).toFixed(2) + " GB"
  : n >= 1e6 ? (n / 1e6).toFixed(1) + " MB" : Math.round(n / 1024) + " KB";
async function refreshModels() {
  const info = await invoke("model_manager_info");
  const wrap = $("model-list");
  wrap.innerHTML = "";
  for (const it of info.items) {
    const row = document.createElement("div");
    row.className = "file-row";
    const label = document.createElement("span");
    label.style.flex = "1";
    label.textContent = `${it.label} — ${it.exists ? fmtBytes(it.size_bytes) : "tidak ada"}`;
    row.appendChild(label);
    if (it.deletable && it.exists) {
      const del = document.createElement("button");
      del.className = "ghost danger-text"; del.textContent = "Hapus";
      del.addEventListener("click", async () => {
        if (!(await confirmDialog(`Hapus ${it.label} (${fmtBytes(it.size_bytes)})?\n${it.path}`,
          { danger: true, okLabel: t("modal_delete") }))) return;
        try {
          await invoke("delete_component", { id: it.id, force: false });
        } catch (err) {
          if (!(await confirmDialog(String(err) + "\n\nTetap hapus?",
            { danger: true, okLabel: t("modal_delete") }))) return;
          try {
            await invoke("delete_component", { id: it.id, force: true });
          } catch (err2) { setStatus(String(err2)); return; }
        }
        setStatus(`${it.label} dihapus.`);
        refreshModels();
      });
      row.appendChild(del);
    }
    wrap.appendChild(row);
  }
  $("model-total").textContent =
    `Folder data: ${info.data_dir} · total ${fmtBytes(info.data_dir_bytes)}`;
}
$("model-refresh")?.addEventListener("click", refreshModels);
$("update-check")?.addEventListener("click", async () => {
  const repo = $("update-repo").value.trim();
  const s = (await invoke("store_get", { name: "settings" })) || {};
  s.update_repo = repo;
  await invoke("store_save", { name: "settings", data: s });
  $("update-status").textContent = "Mengecek…";
  try {
    const r = await invoke("check_update", { repo });
    $("update-status").textContent = !r.configured ? r.message
      : r.update_available ? `Update tersedia: ${r.latest} (sekarang v${r.current}) ${r.url}`
      : `Sudah versi terbaru (v${r.current}).`;
  } catch (err) { $("update-status").textContent = String(err); }
});
loadProjects();
loadV06Settings();
refreshModels().catch(() => {});
