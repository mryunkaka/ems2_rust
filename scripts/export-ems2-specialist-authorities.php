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
    $assessments = $pdo->query("SELECT a.id AS source_id,a.assessment_code,u.unit_code,
        a.promotion_request_id AS request_id,u.full_name AS user_name,u.citizen_id,r.from_position,r.to_position,
        assessor.full_name AS assessor,a.clinical_score AS clinical,a.training_score AS training,
        a.readiness_score AS readiness,a.total_score AS total,a.recommendation,a.notes,a.assessed_at
        FROM specialist_promotion_assessments a
        JOIN position_promotion_requests r ON r.id=a.promotion_request_id
        JOIN user_rh u ON u.id=a.assessed_user_id
        JOIN user_rh assessor ON assessor.id=a.assessor_user_id")->fetchAll(PDO::FETCH_ASSOC);
    $authorizations = $pdo->query("SELECT a.id AS source_id,a.authorization_code,u.unit_code,u.full_name AS user_name,
        a.specialty_name AS specialty,a.privilege_scope AS scope,a.effective_date AS effective,
        a.expiry_date AS expiry,a.status,assessment.assessment_code,approver.full_name AS approver,a.notes
        FROM specialist_authorizations a JOIN user_rh u ON u.id=a.user_id
        LEFT JOIN specialist_promotion_assessments assessment ON assessment.id=a.assessment_id
        LEFT JOIN user_rh approver ON approver.id=a.approved_by")->fetchAll(PDO::FETCH_ASSOC);
    foreach ($assessments as &$row) $row['unit_code'] = ems_normalize_unit_code($row['unit_code']);
    unset($row);
    foreach ($authorizations as &$row) $row['unit_code'] = ems_normalize_unit_code($row['unit_code']);
    unset($row);
    $pdo->rollBack();
    echo json_encode(compact('assessments','authorizations'), JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 specialist authority export failed\n");
    exit(1);
}
