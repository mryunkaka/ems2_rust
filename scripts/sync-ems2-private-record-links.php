<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT id,record_code,patient_name,patient_citizen_id
        FROM medical_records WHERE visibility_scope='forensic_private'")->fetchAll(PDO::FETCH_ASSOC);
    echo json_encode($rows, JSON_THROW_ON_ERROR);
} finally {
    $pdo->rollBack();
}
