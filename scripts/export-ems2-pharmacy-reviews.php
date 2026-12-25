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
    $rows = $pdo->query("SELECT id,unit_code,review_date,medic_user_id,anomaly_score_snapshot,
        suspicious_tx_count,same_second_batch_count,estimated_loss_amount,status,question_prompt,
        medic_statement,reviewer_notes,reviewed_by,reviewed_at,created_at,updated_at
        FROM farmasi_audit_reviews ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source review export failed\n");
    exit(1);
}
