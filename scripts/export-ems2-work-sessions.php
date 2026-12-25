<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root || !is_file($root . '/config/database.php')) {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT s.id,s.user_id,s.medic_name,s.medic_jabatan,
        s.session_start,s.session_end,s.duration_seconds,s.end_reason,s.ended_by_user_id,
        s.session_number,u.full_name,u.citizen_id,u.unit_code,
        u.kode_nomor_induk_rs,u.tanggal_masuk,u.tanggal_lahir_ic,u.no_hp_ic
        FROM user_farmasi_sessions s LEFT JOIN user_rh u ON u.id=s.user_id ORDER BY s.id")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 work session export failed\n");
    exit(1);
}
