<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $inbox = $pdo->query("SELECT id,user_id,title,message,type,is_read,created_at FROM user_inbox ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query("SELECT id,full_name,citizen_id,unit_code,tanggal_lahir_ic,no_hp_ic,kode_nomor_induk_rs FROM user_rh")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode(['inbox'=>$inbox,'users'=>$users], JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source inbox export failed\n");
    exit(1);
}
