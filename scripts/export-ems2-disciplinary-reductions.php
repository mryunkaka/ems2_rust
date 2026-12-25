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
    $reductions = $pdo->query('SELECT * FROM disciplinary_point_reductions ORDER BY id')->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query('SELECT id,full_name,citizen_id,unit_code FROM user_rh')->fetchAll(PDO::FETCH_ASSOC);
    $cases = $pdo->query('SELECT id,case_code,subject_user_id FROM disciplinary_cases')->fetchAll(PDO::FETCH_ASSOC);
    $medical = $pdo->query('SELECT id,record_code,patient_name FROM medical_records')->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode(compact('reductions', 'users', 'cases', 'medical'), JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 disciplinary reduction export failed\n");
    exit(1);
}
