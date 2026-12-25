<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
try {
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $rows = $pdo->query("SELECT id,service_type,service_detail,operasi_tingkat,medicine_usage,
        patient_name,location,qty,price,total,payment_type,medic_name,medic_jabatan,created_at,unit_code
        FROM ems_sales ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $result = $rows;
    if (in_array('--with-users', $argv, true)) {
        $users = $pdo->query("SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,
            tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
        $aliases = $pdo->query("SELECT DISTINCT medic_name,medic_user_id AS user_id,unit_code
            FROM sales WHERE medic_user_id IS NOT NULL")->fetchAll(PDO::FETCH_ASSOC);
        $salaryAliases = $pdo->query("SELECT DISTINCT medic_name,medic_user_id AS user_id,unit_code
            FROM salary WHERE medic_user_id IS NOT NULL")->fetchAll(PDO::FETCH_ASSOC);
        $result = ['sales' => $rows, 'users' => $users, 'aliases' => array_merge($aliases, $salaryAliases)];
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Medical services export failed\n"); exit(1);
}
