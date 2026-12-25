<?php
// Read-only export consumed by the reconciliation script.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT full_name,citizen_id,unit_code,is_active,resigned_at,resign_reason,
        sertifikat_heli,sertifikat_heli_valid_from,sertifikat_heli_valid_until FROM user_rh
        WHERE TRIM(COALESCE(sertifikat_heli,'')) <> ''")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source certificate audit failed\n");
    exit(1);
}
