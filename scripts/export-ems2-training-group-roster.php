<?php
// Read-only source snapshot for the training group roster.
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
try {
    require $root . '/config/database.php';
    require_once $root . '/config/helpers.php';
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $members = $pdo->query("
        SELECT COALESCE(u.unit_code,'roxwood') AS unit_code,u.batch,u.full_name,u.position,
               COALESCE(a.status,'offline') AS availability_status
        FROM user_rh u LEFT JOIN training_user_availability a ON a.user_id=u.id
        WHERE u.is_active=1 AND u.role='Staff' AND u.batch BETWEEN 1 AND 26
          AND u.position IN ('trainee','paramedic','co_asst')
          AND COALESCE(u.unit_code,'roxwood') IN ('roxwood','alta')
        ORDER BY u.full_name,u.id
    ")->fetchAll(PDO::FETCH_ASSOC);
    $managers = $pdo->query("
        SELECT COALESCE(u.unit_code,'roxwood') AS unit_code,COUNT(*) AS total
        FROM user_rh u JOIN training_user_availability a ON a.user_id=u.id AND a.status='online'
        WHERE u.is_active=1 AND u.role<>'Staff' AND COALESCE(u.unit_code,'roxwood') IN ('roxwood','alta')
        GROUP BY COALESCE(u.unit_code,'roxwood')
    ")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    $managerCounts = [];
    foreach ($managers as $manager) {
        $managerCounts[$manager['unit_code']] = (int)$manager['total'];
    }
    $snapshots = [];
    foreach (['roxwood','alta'] as $unit) {
        for ($batch=1; $batch<=26; $batch++) {
            $snapshots[$unit . ':' . $batch] = ['unit'=>$unit, 'batch'=>$batch, 'data'=>[
                'registered'=>0, 'online'=>0, 'managers_online'=>$managerCounts[$unit] ?? 0, 'members'=>[]
            ]];
        }
    }
    foreach ($members as $member) {
        $key = $member['unit_code'] . ':' . (int)$member['batch'];
        $online = $member['availability_status'] === 'online';
        $snapshots[$key]['data']['registered']++;
        if ($online) $snapshots[$key]['data']['online']++;
        $snapshots[$key]['data']['members'][] = [
            'name'=>(string)$member['full_name'], 'position'=>ems_position_label($member['position']), 'online'=>$online
        ];
    }
    echo json_encode(array_values($snapshots), JSON_THROW_ON_ERROR | JSON_UNESCAPED_UNICODE);
} catch (Throwable $error) {
    if (isset($pdo) && $pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Training roster export failed\n");
    exit(1);
}
