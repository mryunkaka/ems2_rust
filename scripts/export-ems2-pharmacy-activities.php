<?php
// Read-only export for pharmacy activity reconciliation. Keep output private.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT a.id,a.activity_type,a.medic_user_id,a.medic_name,a.description,a.created_at,
        u.citizen_id AS medic_citizen_id,u.full_name AS current_medic_name,
        CASE WHEN LOWER(u.unit_code) IN ('roxwood','alta') THEN LOWER(u.unit_code) ELSE 'roxwood' END AS unit_code
        FROM farmasi_activities a LEFT JOIN user_rh u ON u.id=a.medic_user_id ORDER BY a.id")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source activity export failed\n"); exit(1);
}
