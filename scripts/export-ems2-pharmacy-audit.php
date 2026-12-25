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
    $sales = $pdo->query("SELECT id,tx_hash,unit_code,medic_user_id,medic_name,medic_jabatan,
        consumer_name,package_name,price,created_at,qty_bandage,qty_ifaks,qty_painkiller,synced_to_sheet FROM sales ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query("SELECT DISTINCT u.id,u.full_name,u.citizen_id,u.unit_code,
        u.kode_nomor_induk_rs,u.tanggal_masuk,u.tanggal_lahir_ic,u.no_hp_ic
        FROM user_rh u JOIN sales s ON s.medic_user_id=u.id")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode(['sales' => $sales, 'users' => $users], JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 pharmacy audit export failed\n");
    exit(1);
}
