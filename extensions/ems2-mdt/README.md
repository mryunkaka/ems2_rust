# MDT Roxwood di Firefox VPS

### Instalasi permanen 2.5

Gunakan XPI bertanda tangan Mozilla dari kanal **On your own** di Developer Hub. Berkas ZIP hasil build hanya untuk pengajuan. Saat instalasi, periksa izin untuk domain EMS2 dan MDT. Ekstensi mengirim Citizen ID dari antrean EMS2 ke pencarian MDT dan mengembalikan data profil yang cocok ke EMS2. Gunakan hanya pada Firefox operator Roxwood.

Saat Firefox dimulai, ekstensi menunggu lima detik untuk pemulihan sesi. Ekstensi membuka tab kerja yang belum tersedia di jendela biasa dan membangunkan tab yang ditidurkan. Autostart XFCE di VPS menjalankan Firefox saat desktop masuk. Jika sesi situs kedaluwarsa, operator tetap perlu masuk kembali.

### Instalasi sementara 2.3

Ekstensi membangunkan tab Konsumen Tanpa Profil dan tab kerja MDT yang ditidurkan Firefox. Jika Firefox ditutup, ekstensi sementara ikut dilepas. Setelah Firefox dibuka kembali, gunakan `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** dan pilih `~/snap/firefox/common/ems2-mdt-2.3/manifest.json` pada VPS. Pastikan status **Running**. Selesaikan login dan verifikasi secara manual jika diminta.

Periksa kemajuan dengan `python3 scripts/mdt-backfill-status.py`. Layanan memperbarui permintaan kedaluwarsa setelah 90 detik. Tiga kegagalan beruntun memicu pemberitahuan desktop dengan jeda minimal 15 menit. Pekerjaan farmasi langsung tetap mendapat prioritas.

Gunakan satu instalasi operator. Beri izin situs ekstensi pada domain EMS2 dan MDT. Buka menu Profiles pada tab MDT setelah login. Biarkan Firefox, dashboard EMS2 Programmer Roxwood di unit Roxwood dan sesi MDT Roxwood aktif di jendela reguler yang sama. Muat ekstensi sementara melalui about:debugging#/runtime/this-firefox dengan **Load Temporary Add-on…** dan arsip ZIP. Setelah Firefox ditutup, muat ulang ekstensi. Instalasi permanen memerlukan tanda tangan Mozilla.

Petugas memakai Rekap Farmasi biasa. Ekstensi memakai satu tab kerja dan memeriksa ID pada URL serta kolom Citizen ID sebelum menyimpan nama, tanggal lahir dan jenis kelamin. Petugas tidak menerima sesi Firefox. Pemeriksaan transaksi tetap berlaku.

Lencana EMS berarti periksa sesi dashboard. MDT berarti selesaikan login manual di tab kerja dan buka profil karakter. Jika permintaan kedaluwarsa, pilih **Periksa ulang Citizen ID**. Sinkronisasi manual melalui ikon ekstensi tetap tersedia.

Versi 2.2 mengirim hasil kosong dari pencarian baru ke daftar Komdis untuk diperiksa manual. Gangguan jaringan dan waktu tunggu habis tetap masuk antrean. Layanan ems2-mdt-backfill mencocokkan daftar dengan transaksi setiap 15 detik. Gunakan python3 scripts/mdt-backfill-status.py untuk melihat status lokal. Angka lokal mencakup riwayat antrean sebelum impor ulang.

Versi 2.3 membedakan hasil pencarian parsial dan kecocokan Citizen ID utuh.
Jika pencarian baru hanya menampilkan ID yang lebih panjang dan memuat
teks pencarian, ekstensi menunggu hasil stabil sebelum mengirim status
otomatis tanpa kecocokan ke daftar tinjauan Komdis. Status ini tetap
memerlukan tinjauan manusia. Ekstensi tidak menyalin data profil dari
ID yang berbeda. Hasil lama yang tidak berubah, indikasi halaman lanjutan,
dan kegagalan jaringan tetap menunggu percobaan ulang.

Jalankan uji dengan Chromium Playwright dan layar virtual melalui
`xvfb-run -a python3 scripts/test-mdt-search.py`. Semua halaman uji lokal.

### Antrean privat Saijaan

Masuk sebagai Programmer Roxwood pada kedua dashboard di jendela Firefox yang sama dengan MDT. Ekstensi memeriksa Roxwood lebih dahulu lalu Saijaan. Respons otomatis hanya dikirim ke tab dan domain asal permintaan. Bila tab berpindah domain, pengiriman dibatalkan. Tombol manual di popup khusus untuk Roxwood publik. Uji pemisahan menggunakan `node scripts/test-mdt-sites.cjs`.
