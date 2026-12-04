# Kalem {version}

*An early (alpha) build. Your writing is plain files you own; please keep a backup.*

## What's new

- …

## Which installer?

Kalem comes in two editions. Install **one**:

- **`kalem_{version}_x64-setup.exe`: Kalem.** Everything for writing, with no AI anywhere in it.
- **`kalem-ai_{version}_x64-setup.exe`: Kalem with AI.** Also optional writing assistants and `kalem-mcp` (lets your own AI app read a project). All of it is off until you set it up. After an update, an AI app connected through `kalem-mcp` reconnects.

Both install to the same place, so installing one replaces the other. To switch editions, uninstall Kalem first (Settings › Apps), then install the other one. Your projects are untouched either way.

## "Windows protected your PC"

This build is **not code-signed yet** (signing certificates cost money; Kalem will be signed once it's out of the alpha). So the first time you open the installer, Windows shows **"Windows protected your PC"**:

1. Click **More info**.
2. Click **Run anyway**.

Your antivirus may also ask once. If **Smart App Control** is on, Windows may block the installer outright; it can't be allowed per app.

Updates installed from inside Kalem are **signed and checked** before they install, and show no such prompt.

## Check your download (optional)

Each file's SHA-256 is in `SHA256SUMS`. In PowerShell:

```
Get-FileHash .\kalem_{version}_x64-setup.exe -Algorithm SHA256
```

or in a Command Prompt: `certutil -hashfile kalem_{version}_x64-setup.exe SHA256`. The result must equal the line in `SHA256SUMS`.

## Updates and privacy

Kalem checks for updates about once a day, only after you've seen its first-launch note, and you can turn this off in Settings › Updates. A check asks `updates.kalem.ink` for one small file and sends no ID and nothing from your projects. While it's off, Kalem never goes online for updates. (Windows' own WebView2 / Edge updates and SmartScreen are Windows', not Kalem's.)

---

# Kalem {version} (Bahasa Indonesia)

*Versi awal (alfa). Tulisan Anda berupa file biasa milik Anda sendiri; tetap buat cadangan.*

## Yang baru

- …

## Pasang yang mana?

Kalem punya dua edisi. Pasang **salah satu**:

- **`kalem_{version}_x64-setup.exe`: Kalem.** Semua untuk menulis, tanpa AI sama sekali.
- **`kalem-ai_{version}_x64-setup.exe`: Kalem dengan AI.** Ditambah asisten menulis opsional dan `kalem-mcp` (agar aplikasi AI Anda sendiri bisa membaca proyek). Semuanya mati sampai Anda menyiapkannya. Setelah pembaruan, aplikasi AI yang tersambung lewat `kalem-mcp` menyambung ulang.

Keduanya terpasang di tempat yang sama, jadi memasang yang satu menggantikan yang lain. Untuk berganti edisi, copot Kalem dulu (Pengaturan › Aplikasi), lalu pasang edisi lainnya. Proyek Anda tidak tersentuh.

## "Windows protected your PC"

Build ini **belum ditandatangani** (sertifikat penandatanganan berbayar; Kalem akan ditandatangani setelah keluar dari tahap alfa). Jadi saat penginstal pertama kali dibuka, Windows menampilkan **"Windows protected your PC"**:

1. Klik **More info**.
2. Klik **Run anyway**.

Antivirus Anda mungkin juga bertanya sekali. Jika **Smart App Control** aktif, Windows bisa langsung memblokir penginstal; ini tidak bisa diizinkan per aplikasi.

Pembaruan yang dipasang dari dalam Kalem **ditandatangani dan diperiksa** sebelum dipasang, dan tidak memunculkan peringatan itu.

## Periksa unduhan Anda (opsional)

SHA-256 tiap file ada di `SHA256SUMS`. Di PowerShell:

```
Get-FileHash .\kalem_{version}_x64-setup.exe -Algorithm SHA256
```

atau di Command Prompt: `certutil -hashfile kalem_{version}_x64-setup.exe SHA256`. Hasilnya harus sama dengan baris di `SHA256SUMS`.

## Pembaruan dan privasi

Kalem memeriksa pembaruan sekitar sekali sehari, hanya setelah Anda melihat catatan pembuka pertamanya, dan bisa dimatikan di Pengaturan › Pembaruan. Pemeriksaan hanya meminta satu file kecil dari `updates.kalem.ink` dan tidak mengirim ID atau apa pun dari proyek Anda. Selama dimatikan, Kalem tidak pernah online untuk pembaruan. (Pembaruan WebView2 / Edge dan SmartScreen adalah milik Windows, bukan Kalem.)
