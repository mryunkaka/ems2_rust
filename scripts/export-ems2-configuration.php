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
    $tables = ['packages', 'position_promotion_requirements', 'medical_regulations',
        'restaurant_settings', 'sertifikat_heli_settings', 'recruitment_portal_settings', 'farmasi_online_settings'];
    $data = [];
    foreach ($tables as $table) {
        $data[$table] = $pdo->query("SELECT * FROM $table ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    }
    $data['users'] = $pdo->query('SELECT id,full_name,citizen_id,unit_code FROM user_rh')->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($data, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 configuration export failed\n");
    exit(1);
}
