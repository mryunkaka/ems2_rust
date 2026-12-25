<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) exit(1);
require $root . '/config/database.php';
try {
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $rows = $pdo->query('SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,
        tanggal_lahir_ic,no_hp_ic,position,updated_at,is_active,resigned_at,resigned_by,resign_reason,reactivated_at,reactivated_by,reactivated_note,
        cuti_start_date,cuti_end_date,cuti_days_total,cuti_original_days,cuti_status,cuti_approved_by,
        cuti_approved_at,cuti_ended_at,cuti_ended_by FROM user_rh')->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source roster position export failed\n");
    exit(1);
}
