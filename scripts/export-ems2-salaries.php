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
    $rows = $pdo->query("SELECT id,medic_user_id,medic_name,medic_jabatan,period_start,period_end,
        total_transaksi,total_item,total_rupiah,bonus_40,status,paid_by,paid_at,unit_code FROM salary")->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query("SELECT DISTINCT u.id,u.full_name,u.citizen_id,u.unit_code,
        u.kode_nomor_induk_rs,u.tanggal_masuk,u.tanggal_lahir_ic,u.no_hp_ic
        FROM user_rh u JOIN salary s ON s.medic_user_id=u.id")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode(['rows' => $rows, 'users' => $users], JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 salary export failed\n");
    exit(1);
}
