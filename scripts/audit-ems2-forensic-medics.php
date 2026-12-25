<?php
// Read-only export for the forensic staff parity audit.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    throw new RuntimeException('EMS2_SOURCE_ROOT required');
}
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_lahir_ic,no_hp_ic,
        position,batch,is_active,
        resigned_at,resign_reason,cuti_status,cuti_start_date,cuti_end_date,tanggal_masuk,
        tanggal_naik_paramedic,tanggal_naik_co_asst,tanggal_naik_dokter,tanggal_naik_dokter_spesialis,
        sertifikat_operasi_plastik,sertifikat_operasi_kecil,sertifikat_operasi_besar,
        sertifikat_class_paramedic,sertifikat_class_co_asst,file_visum,file_ktp,file_kta,file_skb
        FROM user_rh WHERE position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')")->fetchAll(PDO::FETCH_ASSOC);
    echo json_encode($rows, JSON_THROW_ON_ERROR);
} finally {
    $pdo->rollBack();
}
