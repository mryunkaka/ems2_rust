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
    $data = [];
    $columns = $pdo->query("SHOW COLUMNS FROM sertifikat_heli_registrations")->fetchAll(PDO::FETCH_COLUMN);
    $optional = [];
    foreach (['cancellation_reason', 'cancelled_at'] as $column) {
        $optional[] = in_array($column, $columns, true) ? $column : "NULL AS $column";
    }
    $cancellation = implode(',', $optional);
    $queries = [
        'registrations' => "SELECT id,user_id,settings_id,user_name,user_jabatan,user_division,status,registered_at,$cancellation FROM sertifikat_heli_registrations ORDER BY id",
        'periods' => 'SELECT id,start_datetime,end_datetime,max_slots,min_jabatan FROM sertifikat_heli_settings ORDER BY id',
        'users' => 'SELECT id,citizen_id,full_name,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh ORDER BY id',
    ];
    foreach ($queries as $key => $query) {
        $data[$key] = $pdo->query($query)->fetchAll(PDO::FETCH_ASSOC);
    }
    $pdo->rollBack();
    echo json_encode($data, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source Heli export failed\n");
    exit(1);
}
