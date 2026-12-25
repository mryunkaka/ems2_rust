# Operasi dua rumah sakit

Kedua layanan menggunakan biner dan aset yang sama. Jalankan `python3 scripts/deploy-ems2-rust.py` dari repo dengan akun operator, di luar proses web. Skrip memigrasikan Roxwood dan Alta lalu memulai ulang kedua web dan kedua worker. Skrip memeriksa login di gateway dan kedua layanan lokal.

| Unit | Port loopback | Skema | Role aplikasi | Direktori kerja |
| --- | --- | --- | --- | --- |
| Roxwood | 18082 | public | ems_rox | /mnt/project/ems2-rust |
| Alta | 18083 | alta | ems_alta | /mnt/project/ems2-alta |

Nginx pada 8082 membaca pilihan rumah sakit. Cookie pilihan hanya menentukan layanan tujuan. Masing-masing layanan memvalidasi sesi dan perangkat pada basis data sendiri. Identitas nomor 5 di Alta memerlukan perangkat Programmer Roxwood yang masih aktif. Jangan memberikan akses lintas unit melalui izin pengguna. Jika menambah fitur, gunakan tabel tanpa awalan skema, direktori penyimpanan relatif, dan konteks `unit_scope`. Hindari ID pengguna global dalam kode baru.

Berkas `isolate.sql` dan `migration-role.sql` mencatat tahap pemisahan satu kali pada 24 Desember 2026. Jangan mengulanginya pada basis data aktif. Arsip awal tetap berada di public dengan pembatasan baris. Akun pemilik skema tidak boleh digunakan untuk menjalankan aplikasi. Konfigurasi layanan berada di ~/.config/ems2-rust dengan izin 0600. File alta-migrate.url hanya digunakan proses migrasi. Hindari menulis konfigurasi ini ke log.

Jalankan `bash deploy/hospitals/timers.sh` bila jadwal internal Roxwood berubah. Delapan jadwal internal mengikuti layanan masing-masing. Impor historis lama tetap di sisi sumber. Jangan arahkan sinkronisasi lama ke Alta. Kunci AI, OCR, koneksi Medical Center, spreadsheet dan push milik Roxwood tidak boleh digunakan untuk Alta. Siapkan kredensial Alta dan periksa target integrasi sebelum mengaktifkan sinkronisasi eksternal.

Cadangan pra-pemisahan disimpan di luar repo. Pemulihan penuh harus diuji di basis data terpisah termasuk pemilik skema, kebijakan baris dan fungsi validasi perangkat sebelum mengganti data aktif.

## Iframe Roxwood

Gateway mengizinkan induk HTTPS imeroleplay.com dan mdt.imeroleplay.com untuk Roxwood. Alta hanya menerima induk dari origin yang sama. Setiap induk dalam rantai iframe harus diizinkan, termasuk origin NUI FiveM jika ada. Dapatkan nilai persis dari location.origin di setiap induk sebelum menambahkannya ke ems_frame_policy. Jangan memakai wildcard global.

Gunakan https://roxwoodhospitalime.my.id/ untuk aplikasi dan ekstensi produksi melalui gateway 8082. Hindari penambahan X-Frame-Options SAMEORIGIN atau CSP frame-ancestors kedua di CDN. Pastikan browser mengizinkan cookie pihak ketiga untuk sesi tersemat. Jalankan node scripts/test-iframe.cjs dengan Playwright Chromium. Skrip memakai halaman induk uji dan halaman login publik tanpa mengirim kredensial.

Untuk tablet bawaan gunakan URL root, tanpa instalasi resource. Gateway memuat tablet-entry.html hanya pada GET iframe root Roxwood. Setelah mengedit skrip jalankan python3 scripts/build-tablet-entry.py, pasang tablet-entry.html ke /etc/nginx/ems-tablet-entry.html dan gateway.conf ke /etc/nginx/conf.d/ems-hospitals.conf, lalu nginx -t dan reload. Uji dengan node scripts/test-ime-tablet.cjs. Cookie ems_nui0 sampai ems_nui2 hanya menentukan origin CSP FiveM, tanpa hak akses akun.

## Impor ulang cPanel

Setelah isolasi awal, jalankan `psql -v ON_ERROR_STOP=1 -f deploy/hospitals/normalize-import-permissions.sql` sebagai pemilik tabel pada database tujuan sebelum impor replica. Jalankan kembali bila tabel public.user_rh dibuat ulang. Skrip menonaktifkan flag lama can_view_all_units dan menjaga agar impor replica berikutnya tidak memulihkannya. Jangan ulangi isolate.sql untuk perbaikan ini.
