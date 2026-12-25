# MDT Roxwood di Firefox VPS

Gunakan satu instalasi operator. Beri izin situs ekstensi pada domain EMS2 dan MDT. Buka menu Profiles pada tab MDT setelah login. Biarkan Firefox, dashboard EMS2 Programmer Roxwood di unit Roxwood dan sesi MDT Roxwood aktif di jendela reguler yang sama. Muat ekstensi sementara melalui about:debugging#/runtime/this-firefox dengan **Load Temporary Add-on…** dan arsip ZIP. Setelah Firefox ditutup, muat ulang ekstensi. Instalasi permanen memerlukan tanda tangan Mozilla.

Petugas memakai Rekap Farmasi biasa. Ekstensi memakai satu tab kerja dan memeriksa ID pada URL serta kolom Citizen ID sebelum menyimpan nama, tanggal lahir dan jenis kelamin. Petugas tidak menerima sesi Firefox. Pemeriksaan transaksi tetap berlaku.

Lencana EMS berarti periksa sesi dashboard. MDT berarti selesaikan login manual di tab kerja dan buka profil karakter. Jika permintaan kedaluwarsa, pilih **Periksa ulang Citizen ID**. Sinkronisasi manual melalui ikon ekstensi tetap tersedia.

Versi 2.2 mengirim hasil kosong dari pencarian baru ke daftar Komdis untuk diperiksa manual. Gangguan jaringan dan waktu tunggu habis tetap masuk antrean. Layanan ems2-mdt-backfill mencocokkan daftar dengan transaksi setiap lima menit. Gunakan python3 scripts/mdt-backfill-status.py untuk melihat status lokal. Angka lokal mencakup riwayat antrean sebelum impor ulang.
