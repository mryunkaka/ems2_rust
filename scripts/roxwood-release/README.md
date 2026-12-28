# Rilis Roxwood di VPS

Uji perubahan di lingkungan privat sebelum melakukan commit dan push ke main. Timer pengguna ems2-publish memeriksa main di GitHub setiap menit ketika layanan selesai. Hanya riwayat maju yang diterima. Sumber build berasal dari arsip commit. Perubahan lokal di direktori pengembangan dan data Saijaan tidak disalin.

Layanan menjalankan pemeriksaan TypeScript, uji ekstensi dan pilihan farmasi, build frontend, tiga rangkaian tes Rust pada PostgreSQL sementara, dan build Rust terkunci. Setelah memeriksa kembali versi remote, layanan menjalankan migrasi Roxwood. Gunakan migrasi yang kompatibel dengan versi sebelumnya. Pemulihan aplikasi tidak membatalkan migrasi database.

Direktori /mnt/project/ems2-public/current menunjuk ke rilis aktif untuk web utama, cadangan dan worker wawancara Roxwood. Konfigurasi .env dan storage tetap milik Roxwood. Alta dan Saijaan memiliki siklus terpisah. Salinan deploy.sh di luar checkout serta unit systemd hanya diperbarui administrator VPS. Batasi akses tulis main kepada pengelola tepercaya karena kode branch tersebut dijalankan di VPS.

Periksa dengan `systemctl --user status ems2-publish.timer`, `journalctl --user -u ems2-publish -n 50` dan `readlink /mnt/project/ems2-public/current`. Hentikan timer sebelum pemulihan manual. Untuk beralih ke rilis sebelumnya, buat tautan simbolik sementara ke direktori rilis yang diketahui baik lalu gunakan `mv -Tf` ke current. Mulai ulang ems2-roxwood-standby, lalu ems2-rust dan ems2-rust-interview-worker.
