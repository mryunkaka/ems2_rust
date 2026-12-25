# Akses halaman EMS2 Rust

Aturan ini dipakai oleh middleware web sebelum handler dan oleh penyaring menu Inertia. Handler tetap memeriksa hak atas data, unit, kepemilikan, status permohonan dan izin khusus. Mengetahui URL atau ID data tidak menggantikan pemeriksaan itu.

## Level akun

Pilihan akun mengikuti delapan label EMS2 dalam `config/helpers.php`. Staff dan Interviewer & Trainer berada di luar kelompok manajer. Probation Manager, Assisten Manager, Lead Manager, Head Manager, Vice Director dan Director masuk kelompok manajer. Nilai lama Staff Manager dan Assistant Manager dibaca sebagai Assisten Manager. Manager dibaca sebagai Head Manager. Daftar ini tidak mengubah baris akun lama secara massal.

## Batas divisi

| Area | Syarat untuk masuk |
| --- | --- |
| Manajemen pengguna, dokumen akun dan ekspor | Manajer atau Interviewer & Trainer di luar HR dengan akses Human Resource |
| Validasi pengguna | Manajer atau Interviewer & Trainer di luar HR dengan akses Human Resource |
| Monitoring cuti | Manajer dengan akses Human Resource |
| Riwayat cuti | Akses Human Resource, di luar jalur Interviewer & Trainer HR |
| Rekrutmen medis | Manajer divisi manajemen atau Interviewer & Trainer Human Resource |
| Rekrutmen asisten manajer, keputusan, ekspor kandidat dan obrolan rekrutmen internal | Manajer divisi manajemen. Aksi khusus tetap mengikuti pemeriksaan handler |
| Kasus disiplin, indikasi, surat peringatan dan pengurangan manual | Akses divisi Disciplinary Committee |
| Validasi pengurangan poin | Akses Disciplinary Committee |
| Pengaturan nilai otomatis | Manajer pada Disciplinary Committee |
| Pengaturan dan riwayat kerja sama | Manajer pada General Affair |
| Pengelolaan event dan pengaturan restoran | Manajer atau Interviewer & Trainer dengan akses General Affair dan memenuhi batas unit |
| Daftar sertifikat heli | Akses General Affair dan memenuhi batas unit. Pendaftaran memiliki jalur sendiri |
| Daftar spesialis, operasi, pelatihan, penilaian dan otorisasi | Akses Medical Affair dengan pemeriksaan tambahan per aksi |
| Review dan syarat promosi | Manajer atau Interviewer & Trainer dengan akses Medical Affair. Pengajuan milik sendiri tetap terpisah |
| Monitoring Medical Center | Executive atau Programmer Roxwood |
| Surat dan lampiran | Registri mengikuti divisi. Surat untuk seluruh manajemen tidak tersedia bagi Medis, termasuk sebagai referensi Roxy |
| Forensik | Hak modul dan izin per pengguna tetap diperiksa oleh handler Forensik |

Roxwood dan Alta menerapkan aturan HR yang sama untuk manajemen akun, validasi, dokumen dan ekspor. General Affair tidak memperoleh akses tersebut.

Executive dan Secretary mewarisi akses menu divisi lain. Human Capital mewarisi Human Resource dan Disciplinary Committee. Forensic mewarisi Medical Affair. Syarat divisi persis, misalnya pengaturan kerja sama, tetap berlaku. Programmer Roxwood memiliki pengecualian pada pemeriksaan halaman sesuai EMS2. Hak khusus pada handler tetap berlaku.

Akun Medis tidak memperoleh halaman divisi lain hanya karena berlevel manajer. Fungsi lintas divisi seperti pengajuan pribadi, akses surat divisi sendiri, serta fitur manajer umum tetap mengikuti aturan masing-masing. Akun trainee tanpa divisi diperlakukan sebagai Medis. Pembatasan trainee, unit Alta, cuti aktif dan kelengkapan profil diterapkan terpisah.

## Acuan implementasi

- `src/http/middleware/dashboard_access.rs` menyatukan pemetaan rute Rust dan alias PHP serta aturan divisi.
- `src/http/middleware/mod.rs` menolak aksi dan permintaan JSON tanpa hak dengan HTTP 403. Navigasi biasa yang ditolak diarahkan kembali ke dashboard.
- `src/http/middleware/handle_inertia_requests.rs` menyaring menu dan hasil pencarian, termasuk pembatasan unit dan izin Forensik.
- `tests/dashboard_divisions.rs` memuat skenario penolakan lintas divisi, pergantian divisi dan akses pewawancara untuk tahap pengujian berikutnya.

Jika sidebar lama menawarkan tautan yang ditolak oleh penjaga halaman, pembatasan halaman diutamakan. Jika handler lama hanya memeriksa peran tanpa membatasi divisi, modul administratif dibatasi mengikuti pembagian menu divisi sesuai permintaan migrasi.
