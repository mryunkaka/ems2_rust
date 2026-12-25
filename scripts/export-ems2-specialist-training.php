<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root || !is_file($root . '/config/database.php')) {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/database.php';
require_once $root . '/config/helpers.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT t.training_code,u.unit_code,u.full_name AS user_name,u.position,
        t.training_name,t.provider_name,t.category,t.certificate_number,t.start_date,t.end_date,t.status,t.notes
        FROM specialist_training_records t JOIN user_rh u ON u.id=t.user_id
        ORDER BY t.start_date DESC,t.id DESC")->fetchAll(PDO::FETCH_ASSOC);
    foreach ($rows as &$row) $row['unit_code'] = ems_normalize_unit_code($row['unit_code']);
    unset($row);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 specialist training export failed\n");
    exit(1);
}
