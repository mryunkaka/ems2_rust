<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT id,start_datetime,end_datetime,max_slots,min_jabatan,created_at,updated_at
        FROM sertifikat_heli_settings ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source Heli period export failed\n");
    exit(1);
}
