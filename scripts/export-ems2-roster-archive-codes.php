<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) exit(1);
require $root . '/config/database.php';
try {
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $leaves = $pdo->query('SELECT request_code FROM cuti_requests')->fetchAll(PDO::FETCH_COLUMN);
    $cases = $pdo->query('SELECT case_code FROM disciplinary_cases')->fetchAll(PDO::FETCH_COLUMN);
    $pdo->rollBack();
    echo json_encode(['leaves' => $leaves, 'cases' => $cases], JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source archive code export failed\n");
    exit(1);
}
