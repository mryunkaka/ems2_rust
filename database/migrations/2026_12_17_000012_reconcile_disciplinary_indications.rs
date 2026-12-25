use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"INSERT INTO disciplinary_indications (id,code,name,description,default_points,tolerance_type,is_active)
SELECT id,code,name,description,points,tolerance,1 FROM (VALUES
(17, 'pasal_1_01', 'Pasal 1.01', 'Melakukan segala jenis perampokan.', 100, 'non_tolerable'),
(18, 'pasal_1_02', 'Pasal 1.02', 'Membawa atau menyimpan barang ilegal dalam bentuk apapun.', 100, 'non_tolerable'),
(19, 'pasal_1_03', 'Pasal 1.03', 'Melakukan transaksi narkoba dan menjadi gembong narkoba', 100, 'non_tolerable'),
(20, 'pasal_1_04', 'Pasal 1.04', 'Membawa atau menyimpan senjata ilegal (bernomor seri).', 100, 'non_tolerable'),
(21, 'pasal_1_05', 'Pasal 1.05', 'Melakukan transaksi senjata ilegal dan menjadi pemasok senjata (Barham).', 100, 'non_tolerable'),
(22, 'pasal_1_06', 'Pasal 1.06', 'Membunuh warga dan sesama anggota EMS.', 100, 'non_tolerable'),
(23, 'pasal_1_07', 'Pasal 1.07', 'Melakukan gang war dan bergabung kelompok atau gang kriminal.', 100, 'non_tolerable'),
(24, 'pasal_1_08', 'Pasal 1.08', 'Mendistribusikan atau menjual obat-obatan di luar farmasi kepada pihak lain.', 100, 'non_tolerable'),
(5, 'data_breach', 'Pelanggaran Berat Lainnya', 'Pelanggaran lintas instansi atau kota. 

Contoh: 

● Terlibat kasus dengan LSPD 

● Tindak kriminal berat 

● Pelanggaran yang merusak nama instansi', 70, 'non_tolerable'),
(36, 'pasal_2_12', 'Pasal 2.12', 'Melukai warga dan sesama EMS hingga ( Cedera berat atau koma ).', 50, 'non_tolerable'),
(37, 'pasal_2_13', 'Pasal 2.13', 'Bekerja sama dengan street gang atau kelompok ilegal yang merugikan rumah sakit.', 50, 'non_tolerable'),
(38, 'pasal_2_14', 'Pasal 2.14', 'Melakukan malpraktek operasi.', 50, 'non_tolerable'),
(39, 'pasal_2_15', 'Pasal 2.15', 'Melakukan tindakan korupsi dalam bentuk apa pun.', 50, 'non_tolerable'),
(40, 'pasal_2_16', 'Pasal 2.16', 'Melakukan kolusi dalam kenaikan jabatan.', 50, 'non_tolerable'),
(41, 'pasal_2_17', 'Pasal 2.17', 'Bekerja sama dengan warga terkait kepentingan rumah sakit di luar SOP.', 50, 'non_tolerable'),
(42, 'pasal_2_18', 'Pasal 2.18', 'Penyalahgunaan jabatan atau akses.

 Contoh:

- Menggunakan wewenang untuk keuntungan pribadi

- Memberikan akses ilegal kepada pihak lain

- Manipulasi sistem', 50, 'non_tolerable'),
(3, 'insubordination', 'Pasal 2.19', 'Pelanggaran aturan RP. 

Contoh:

- Powergaming

- Metagaming

- Fail RP yang berdampak besar', 50, 'non_tolerable'),
(44, 'pasal_2_20', 'Pasal 2.20', 'Melakukan tindakan kriminal ringan yang menyebabkan mendapatkan hukuman penjara (diluar barang haram/ilegal dll). Seperti :

-Terbukti memiliki kulit hewan atau hewan yang di lindungi.', 50, 'non_tolerable'),
(1, 'late_reporting', 'Ketidakpatuhan Terhadap Atasan', 'Mengabaikan instruksi ataupun arahan dari atasan.', 30, 'tolerable'),
(25, 'pasal_2_01', 'Pasal 2.01', 'Melukai warga dan sesama EMS ( Cedera sedang ).', 30, 'tolerable'),
(26, 'pasal_2_02', 'Pasal 2.02', 'Melalaikan tugas sebagai anggota medis.', 30, 'tolerable'),
(27, 'pasal_2_03', 'Pasal 2.03', 'Memperjualbelikan KTP/Identitas warga.', 30, 'tolerable'),
(28, 'pasal_2_04', 'Pasal 2.04', 'Menyebarkan informasi pasien atau rumah sakit yang tidak valid.', 30, 'tolerable'),
(29, 'pasal_2_05', 'Pasal 2.05', 'Menggunakan senjata legal tidak sesuai tempat dan waktu.', 30, 'tolerable'),
(30, 'pasal_2_06', 'Pasal 2.06', 'Tidak menjalankan kewajiban sebagai saksi ahli.', 30, 'tolerable'),
(31, 'pasal_2_07', 'Pasal 2.07', 'Penolakan Memberikan Pelayanan Medis', 30, 'tolerable'),
(32, 'pasal_2_08', 'Pasal 2.08', 'Memberikan regulasi yang tidak sesuai dengan ketentuan regulasi yang telah dibuat.', 30, 'tolerable'),
(33, 'pasal_2_09', 'Pasal 2.09', 'Melempar operasi atau penangan pertama ke pihak lain tanpa alasan yang jelas.', 30, 'tolerable'),
(34, 'pasal_2_10', 'Pasal 2.10', 'Pelanggaran etika serius terhadap staff.

Contoh : 

- Intimidasi atau ancaman terhadap staff lain

- Toxic behavior yang mengganggu kerja tim

- Penyalahgunaan komunikasi untuk menyerang personal', 30, 'tolerable'),
(35, '2_11', 'Pasal 2.11', 'Mengabaikan struktur komando. Contoh:

- Tidak menjalankan instruksi atasan

- Membantah perintah tanpa alasan valid

- Bertindak di luar koordinasi', 30, 'tolerable'),
(4, 'misconduct', 'Penyalahgunaan Kendaraan Heli', 'Menggunakan kendaraan tanpa mempunyai lisensi (helikopter).', 30, 'tolerable'),
(54, 'pasal_3_10', 'Pasal 3.10', 'Melakukan tindakan di luar SOP tanpa izin atasan.', 20, 'tolerable'),
(55, 'pasal_3_11', 'Pasal 3.11', 'Merespon ke area peperangan tidak sesuai dengan SOP.

Contoh :

- Tidak melakukan koordinasi melalui radio kepada Kepolisian dan memperoleh konfirmasi bahwa area telah dinyatakan aman .', 20, 'tolerable'),
(56, 'pasal_3_12', 'Pasal 3.12', 'Kelalaian dalam prosedur administratif. Contoh:

- Tidak mengisi laporan medis

- Tidak input data pasien ke system

- Mengabaikan prosedur dokumentasi', 20, 'tolerable'),
(57, 'pasal_3_13', 'Pasal 3.13', 'Kelalaian tindakan medis yang berdampak RP. Contoh:

- Salah prosedur penanganan pasien

- Memberikan tindakan tanpa diagnosis yang benar

- Mengabaikan kondisi pasien serius', 20, 'tolerable'),
(58, 'pasal_3_14', 'Pasal 3.14', 'Perilaku yang memicu konflik tidak perlu. 

Contoh:

- Memulai drama IC tanpa alasan kuat

- Adu argumen berlebihan di area kerja

- Mengganggu lingkungan kerja tim', 20, 'tolerable'),
(12, 'penyalahgunaan_kendaraan', 'Pasal 3.15', 'Penggunaan fasilitas di luar kepentingan medis. Contoh:

- Menggunakan ambulance/heli untuk kepentingan pribadi

- Mengemudi tanpa lisensi yang sesuai

- Membawa unit keluar tanpa izin

Secara sadar tidak bertanngung jawab terhadap kendaraan dinas (Situasional)

- Menggunakan kendaraan dinas untuk kepentingan pribadi

- Tidak menggunakan kendaraan dinas saat bertugas', 20, 'tolerable'),
(16, 'pelanggaran_sop_respon_heli', 'Pelanggaran SOP Respon Heli', 'abcde', 20, 'tolerable'),
(45, 'pasal_3_01', 'Pasal 3.01', '- Memakai baju dinas di luar seragam yang telah ditetapkan.

- Memakai seragam EMS tidak sesuai dengan SOP yang telah diberikan.

- Memakai seragam EMS atau baju dinas saat off duty di tempat umum.

- Pemakaian seragam bebas tapi sesuai dengan SOP, di hari sabtu & minggu wajib sopan dan rapi (Wajib Kemeja atau Polo Shirt).', 10, 'tolerable'),
(46, 'pasal_3_02', 'Pasal 3.02', 'Berprilaku tidak sesuai SOP Rumah Sakit.', 10, 'tolerable'),
(47, 'pasal_3_03', 'Pasal 3.03', 'On duty tapi tidak memasuki radio medis

Tidak merespon terhadap panggilan radio sebanyak 3 (tiga) kali berturut-turut tanpa alasan yang sah atau tanpa pemberitahuan sebelumnya kepada Dispatcher maupun atasan yang berwenang .', 10, 'tolerable'),
(48, 'pasal_3_04', 'Pasal 3.04', 'Bertugas ketika dalam pengaruh alkohol (On DUTY).', 10, 'tolerable'),
(49, 'pasal_3_05', 'Pasal 3.05', 'DIilarang melakukan aktivitas yang mengganggu ketertiban, profesionalisme, dan suasana pelayanan di area lobi rumah sakit, seperti berjoget, bercanda secara berlebihan, saling memukul, atau tindakan lain yang tidak mencerminkan etika profesi . 

Ketentuan ini tidak berlaku pada 1 (satu) jam sebelum badai ( Server restart ).', 10, 'tolerable'),
(50, 'pasal_3_06', 'Pasal 3.06', 'Memberikan keterangan palsu.', 10, 'tolerable'),
(51, 'pasal_3_07', 'Pasal 3.07', 'Anggota medis dilarang menyalahgunakan callsign yang tidak sesuai dengan jabatan & divisi yang bersangkutan.', 10, 'tolerable'),
(52, 'pasal_3_08', 'Pasal 3.08', 'Kelalaian dalam menjalankan waktu tugas. 

Contoh:

- AFK saat duty tanpa izin (maksimal 15 menit toleransi)

- Tidak hadir saat dipanggil dalam kondisi urgent

- Duty namun tidak aktif berpartisipas', 10, 'tolerable'),
(53, 'pasal_3_09', 'Pasal 3.09', 'Perilaku yang tidak mencerminkan etika tenaga medis. Contoh:

- Bersikap tidak sopan kepada pasien

- Nada bicara kasar / tidak professional

- Tidak menghargai rekan kerja', 10, 'tolerable')
) AS source(id,code,name,description,points,tolerance)
ON CONFLICT (id) DO UPDATE SET code=EXCLUDED.code,name=EXCLUDED.name,
description=EXCLUDED.description,default_points=EXCLUDED.default_points,
tolerance_type=EXCLUDED.tolerance_type,is_active=1"#).statement().await?;
    tx.query(r#"UPDATE disciplinary_indications SET is_active=0 WHERE id >= 60 AND code IN ('pelanggaran_ringan','pelanggaran_ringan_2','pelanggaran_ringan_3','pelanggaran_ringan_4','pelanggaran_ringan_5','pelanggaran_ringan_6','pelanggaran_sedang','pelanggaran_sedang_2','pelanggaran_sedang_3','pelanggaran_sedang_4','pelanggaran_sedang_5','pelanggaran_sedang_6','pelanggaran_berat','pelanggaran_berat_2','pelanggaran_berat_3','pelanggaran_berat_4','pelanggaran_berat_5','pelanggaran_berat_6','pelanggaran_berat_7')"#).statement().await?;
    Ok(())
}
