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
    $data = [];
    foreach (['cuti_requests', 'resign_requests'] as $table) {
        $data[$table] = $pdo->query("SELECT * FROM $table ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    }
    $data['users'] = $pdo->query('SELECT id,full_name,citizen_id,unit_code,is_active,cuti_status,cuti_start_date,cuti_end_date,cuti_approved_by,resigned_at,resigned_by FROM user_rh')->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($data, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 leave export failed\n");
    exit(1);
}
