<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) exit(1);
require $root . '/config/database.php';
try {
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $rows = $pdo->query("SELECT id,record_code,patient_name,doctor_id,operasi_type FROM medical_records
      WHERE COALESCE(visibility_scope,'standard')='standard' ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $assistants = $pdo->query("SELECT a.medical_record_id,a.assistant_user_id
      FROM medical_record_assistants a JOIN medical_records r ON r.id=a.medical_record_id
      WHERE COALESCE(r.visibility_scope,'standard')='standard'")->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query("SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,
      tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode(['records'=>$rows,'assistants'=>$assistants,'users'=>$users], JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Roster membership export failed\n");
    exit(1);
}
