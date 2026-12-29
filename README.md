# Middle-earth for the Herdr TUI

Tema Lord of the Rings untuk [Herdr](https://herdr.dev) versi terminal, plus menu di sisi kanan yang bisa diklik. Terinspirasi dari [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth), yang dibuat untuk aplikasi desktop Herdr.

## Yang didapat

- Warna Mordor (gelap) dan Shire (terang), nama karakter di tiap agent, nama realm di tiap space, dan suara notifikasi.
- Profil Windows Terminal dengan backdrop.
- Ikon pixel tiap tokoh dan tempat di sidebar, lewat font ikon yang dibuat saat instalasi. Di luar Windows Terminal ikonnya tampil sebagai kotak; ganti ke emoji di menu Setting.
- Menu kanan:

| Menu | Isi |
|---|---|
| Inbox | Note brainstorming yang dijawab Gandalf |
| PR, Issue | Dari GitHub (`gh`) atau GitLab (`glab`) |
| Kanban | Jira atau ClickUp |
| Ringkasan | Yang perlu kamu urus, plus **Buat daily** |
| Files | PDF, Word, Excel, gambar untuk dibaca Gandalf |
| Changes | Perubahan lokal semua repo, dengan diff dan review |
| Worker | Daftar agent, klik untuk pindah |
| Wiki | Cerita 21 tokoh dan 15 tempat, dengan gambar pixel, di panel atau di tab baru |
| Musik | Musik latar santai, epik, atau sedih (dibuat oleh skrip, bukan soundtrack film), atau lagu sendiri (mp3, wav, m4a, wma). Berhenti sementara saat tidak ada jendela Herdr |
| Setting | Pilih gh/glab, sumber Kanban, folder project, dan lainnya |

## Syarat

- Windows 10/11 dan Windows Terminal
- [Herdr](https://herdr.dev) 0.9.3+, Node 18+, git
- Opsional sesuai menu yang dipakai:
  - `omp` yang sudah login, untuk semua fitur Gandalf
  - `gh` (`gh auth login`) atau `glab` (`glab auth login`)
  - token Jira atau ClickUp
  - `claude`, untuk angka pemakaian di pojok kanan atas

## Pasang

```powershell
git clone <url-repo-ini>
cd <folder-repo>
node install.js
```

Update: `git pull`, lalu `node install.js` lagi. Note, setelan, dan cache tidak ditimpa.

Supaya status agent terbaca, pasang integrasi agent yang kamu pakai, misalnya `herdr integration install claude`.

## Setting pertama

Buka menu dengan **Ctrl+Alt+M** (atau `Ctrl+B` lalu `M`), klik **⚙ Setting**:

1. **PR & Issue:** pilih `gh` atau `glab`. Koneksinya dicek dulu sebelum disimpan.
2. **Kanban:** Jira, ClickUp, atau tidak dipakai. Jira Cloud butuh URL, email, dan API token. Jira Server/Data Center cukup URL dan personal access token.
3. **Folder project:** folder yang berisi repo git kamu.
4. Opsional: awalan tiket, folder catatan, skrip VPN, editor.

Token ditaruh di `%APPDATA%\herdr\middle-earth\.env` (tombol **Buka file token** di Setting), jangan di panel:

```
CLICKUP_API_KEY=pk_...
JIRA_API_TOKEN=...
```

## Data dan privasi

- Semua setelan, note, dan file yang diunggah ada di `%APPDATA%\herdr\middle-earth`, di luar repo ini.
- Inbox, Files, Buat daily, dan Minta review **mengirim isinya ke model** yang dipakai `omp`. Jangan masukkan data rahasia tanpa izin. Minta review melewati file seperti `.env` dan key, tapi rahasia yang tertulis di dalam kode tetap terkirim.
- Skrip VPN hanya jalan setelah kamu klik konfirmasi dan menyetujui prompt Administrator.

## Copot

```powershell
herdr plugin unlink middle-earth
```

Lalu kembalikan `%APPDATA%\herdr\config.toml` dari file `.bak-*`, dan hapus folder `%APPDATA%\herdr\middle-earth`.
