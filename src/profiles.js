// Static channel profiles, script templates, and UI presets for NaraSuara.
(function (global) {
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
  sunda: {
    label: "Basa Sunda", lang: "su",
    defaultControl: "warm natural Sundanese Indonesian narration, relaxed Bandung accent, clear pace",
    styles: [
      { role: "hook", label: "Bubuka panasaran", control: "curious, warm Sundanese conversational tone, slightly upbeat" },
      { role: "explanation", label: "Ngobrol santai", control: "relaxed, friendly Sundanese storytelling, natural Bandung accent" },
      { role: "numbers", label: "Itungan jelas", control: "clear and steady Sundanese narration, slight pauses around numbers" },
      { role: "closing", label: "Panutup akrab", control: "warm, encouraging Sundanese closing tone, friendly" },
      { role: "energy", label: "Sumanget", control: "energetic, cheerful Sundanese narration, lively" },
      { role: "relaxed", label: "Dongéng pelan", control: "slow, calm, intimate Sundanese storytelling voice" },
    ],
    example: `[Hook] Sampurasun baraya! Naha loba jalma nu hoyong usaha, tapi hésé ngamimitianana?

[Isi] Lain kusabab teu boga modal, tapi seringna mah sieun gagal sateuacan nyobian. Padahal usaha leutik nu langsung jalan, jauh leuwih hadé tibatan rencana gedé nu ngan ukur dina pikiran.

[Hitungan] Upami sapoé tiasa ngajual 50 gelas, harga Rp5.000 sagelasna, omzetna tos Rp250.000 sapoé. Sabulan tiasa nepi ka Rp7.500.000.

[Penutup] Hayu atuh baraya, mimitian ti nu leutik heula. Nu penting mah tuluy ikhtiar jeung konsisten.`,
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

const CONTROL_UI = {
  clone: { label: "Gaya bicara (opsional)", ph: "mis. sedikit lebih cepat, nada ceria", show: true },
  ultimate: { label: "Gaya bicara (mengikuti rekaman referensi)", ph: "", show: false },
  design: { label: "Deskripsi suara", ph: "mis. suara pria Indonesia dewasa, hangat, tempo sedang", show: true },
};

const ENGINE_LABEL = { ane: "Tercepat · ANE", phonon: "Instan · Phonon (EN)", mlx: "MLX · Audio", fast: "Cepat · Rust/Metal", pytorch: "Kualitas Maksimum · PyTorch" };

const DICT_SEED = [
  { word: "AI", spoken: "e ai" },
  { word: "YouTube", spoken: "yutub" },
  { word: "WhatsApp", spoken: "watsap" },
  { word: "online", spoken: "onlain" },
];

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

global.NaraData = { PROFILES, CONTROL_UI, ENGINE_LABEL, DICT_SEED, TEMPLATES };
})(window);
