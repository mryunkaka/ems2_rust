<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
try {
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $users = $pdo->query('SELECT id,full_name,citizen_id FROM user_rh')->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($users, JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source identity export failed\n");
    exit(1);
}
