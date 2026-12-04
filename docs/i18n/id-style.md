# Kalem's Indonesian: style guide (santai, rapi)

Chosen by the user on 2026-10-27, from these samples:

> “{title}” diubah di luar Kalem. Tulisanmu yang belum tersimpan tetap aman.
>
> Ini proyek Scrivener 2. Buka dulu sekali di Scrivener 3, lalu impor lagi.
>
> Satu tempat yang tenang untuk novelmu. Tulis, rencanakan, dan simpan setiap draf di satu jendela. Bukumu tetap berupa folder berisi file biasa milikmu, dan nggak ada AI kecuali kamu yang minta.

The user is a native speaker and said the current Indonesian reads "weird": stiff, formal, and translated word for word. The goal is Indonesian that a young Indonesian writer would write themselves, not a translation.

## Register
- **"kamu" and "-mu", never "Anda".** "Tulisanmu", "proyekmu", "kamu bisa…".
- **Everyday words, natural Indonesian word order.** Read the English for its meaning, then say that the way an Indonesian would. Don't keep English sentence structure, and don't translate idioms literally.
- **Negation, two voices (user, 2026-10-27):**
  - **"tidak"** in labels, statuses and one-line errors: one clause, no "kamu"/"-mu", nothing that explains ("Pola ini tidak bisa dibaca.", "Tidak ada yang cocok.", "API key tidak bisa disimpan: {reason}").
  - **"nggak"** where the app talks to the writer: hints, explanations ("…, jadi Kalem memakai {name}."), anything with "kamu"/"-mu", anything of two sentences or more.
  - Never "gak", "ga" or "enggak".
- **No chatty particles:** no "aja", "sih", "kok", "dong", "deh", "lho", "ya" at the end, "nih". No slang spellings ("ke-save", "udah", "bikin", "gimana"): it's casual but tidy.
- **Short and plain.** Shorter than the formal version, never longer than needed. UI strings must still fit where the English fits: a button or label stays within about 1.3× the English length.
- **Buttons and menu items:** the base verb, like an instruction: "Simpan", "Buka proyek", "Tambah adegan", "Impor…". Keep "…" when the English has it (it opens a dialog).
- **Messages:** say what happened, then what to do, the way a calm friend would: "File ini nggak bisa dibuka. Coba pilih file .scriv lain."
- **Errors never blame:** "Kalem nggak bisa…", not "Kamu salah…".
- **Everyday loanwords over official forms** (the user's choices): file, folder, link, snapshot, backup, template (not "templat"), API key, Model ID, Regex (the checkbox; not "Ekspresi reguler"), backslash (not "garis miring terbalik"), AI; update only in casual text (the feature is "Pembaruan"); password → "kata sandi". A suffix on a loanword takes a hyphen: "template-nya", "di-backup". Prefer the Indonesian word when it's what people actually say (Pengaturan, Unduh, Cari, Simpan, Hapus, Riwayat).
- **No em-dash asides**, no "bukan X, melainkan Y" framing, no flourishes the English doesn't have.
- Placeholders (`{n}`, `{title}`, `{name}`, …) stay exactly as they are; numbers use the dot for thousands (1.000).

## Glossary (use exactly these)
| English | Indonesian | Note |
|---|---|---|
| project | proyek | |
| endpoint (your own endpoint) | endpoint (Endpoint sendiri) | §14 #40 |
| base URL | base URL | |
| file / folder | file / folder | not "berkas" |
| scene | adegan | |
| chapter / part | bab / bagian | |
| manuscript | naskah | |
| draft (noun) | draf | |
| synopsis | sinopsis | |
| Contents (the sheet) | Daftar Isi | |
| Write (view) | Tulis | |
| Corkboard | Papan | |
| Outliner | Kerangka | |
| Plot (view) | Alur | |
| plotline | jalur cerita | |
| beat (story beat) | beat | |
| History | Riwayat | |
| snapshot | snapshot | was "Cuplikan" (means an excerpt): change it |
| checkpoint | titik simpan | |
| Codex | Kodeks | |
| character / place / item / lore | tokoh / tempat / benda / lore | |
| Research | Riset | |
| web clip / clip | kliping web / kliping | |
| Plan (Snowflake) | Rencana | |
| Compile | Kompilasi | "Kompilasi ke PDF" |
| comment / footnote | komentar / catatan kaki | |
| suggestion (tracked) | saran | |
| revision / round | revisi / putaran | |
| status: To Do / Draft / Revised / Done | Belum / Draf / Direvisi / Selesai | |
| label / keyword | label / kata kunci | |
| collection / smart collection | koleksi / koleksi pintar | |
| template | template | not "templat" (user, 2026-10-27) |
| target (word target) | target | |
| session | sesi | |
| trash | Sampah (the place), "pindahkan ke Sampah" | |
| Settings | Pengaturan | |
| theme | tema | |
| focus mode | mode fokus | |
| Updates / update (noun) | Pembaruan | |
| Restart to update | Mulai ulang untuk memperbarui | |
| sync | sinkronisasi / sinkron | |
| conflict (sync) | konflik | |
| shortlist | daftar pilihan | |
| name generator | pembuat nama | |
| story memory (AI) | memori cerita | |
| model / provider (AI) | model / penyedia | |
| words (count) | kata | "1.234 kata" |

## Examples (formal → santai rapi)
- "Versi Anda yang belum tersimpan dipertahankan." → "Tulisanmu yang belum tersimpan tetap aman."
- "Apakah Anda yakin ingin menghapus?" → "Hapus adegan ini?"
- "Tidak dapat membuka berkas." → "File ini nggak bisa dibuka."
- "Silakan pilih folder." → "Pilih folder."
- "Proyek berhasil dibuat." → "Proyek dibuat."
