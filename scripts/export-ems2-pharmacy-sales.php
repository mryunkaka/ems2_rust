<?php
// Read-only export. Keep stdout private because it contains transaction details.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $data = [];
    foreach ([
        'sales' => "SELECT id,tx_hash,consumer_name,consumer_id,medic_name,medic_user_id,medic_jabatan,unit_code,
            package_id,package_name,price,original_price,cooperation_discount_amount,qty_bandage,qty_ifaks,
            qty_painkiller,keterangan,created_at,identity_id,cooperation_id,cooperation_member_id,
            cooperation_period_type,cooperation_period_key,cooperation_claimed_free,synced_to_sheet FROM sales ORDER BY id",
        'packages' => "SELECT id,name,unit_code FROM packages",
        'users' => "SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,
            tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh",
        'identities' => "SELECT id,citizen_id FROM identity_master",
        'cooperations' => "SELECT id,institution_name,unit_code FROM general_affair_cooperations",
        'members' => "SELECT id,cooperation_id,citizen_id FROM general_affair_cooperation_members"
    ] as $key => $sql) {
        $data[$key] = $pdo->query($sql)->fetchAll(PDO::FETCH_ASSOC);
    }
    $pdo->rollBack();
    echo json_encode($data, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 pharmacy sales export failed\n"); exit(1);
}
