<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') throw new RuntimeException('EMS2_SOURCE_ROOT required');
require $root . '/config/database.php';
$ids = json_decode(stream_get_contents(STDIN), true, 512, JSON_THROW_ON_ERROR);
if (!is_array($ids) || !$ids || array_filter($ids, fn ($id) => !is_int($id) || $id < 1)) {
    throw new RuntimeException('Valid source IDs required');
}
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $placeholders = implode(',', array_fill(0, count($ids), '?'));
    $report = getenv('EMS2_INCLUDE_REPORT') === '1' ? ',r.medical_result_html AS report_html' : '';
    $query = $pdo->prepare("SELECT r.id,r.record_code,r.patient_name,r.patient_citizen_id $report,
        r.source_provider,coalesce(r.visibility_scope,'standard') AS scope,
        lower(coalesce(d.unit_code,c.unit_code,'roxwood')) AS unit
        FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
        LEFT JOIN user_rh c ON c.id=r.created_by WHERE r.id IN ($placeholders)");
    $query->execute($ids);
    $rows = $query->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    throw $error;
}
