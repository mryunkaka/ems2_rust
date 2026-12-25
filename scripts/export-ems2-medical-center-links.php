<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) { exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT m.id AS source_medical_record_id, m.remote_record_id,
        m.source_hospital AS hospital_code, m.record_code, m.patient_name, m.visibility_scope
        FROM medical_records m JOIN medical_record_integrations i
          ON i.provider=m.source_provider AND i.hospital_code=m.source_hospital
          AND i.remote_record_id=m.remote_record_id
        WHERE m.source_provider='medical_center' AND m.source_hospital='roxwood'")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Medical Center link export failed\n");
    exit(1);
}
