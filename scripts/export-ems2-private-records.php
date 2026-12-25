<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $records = $pdo->query("SELECT * FROM medical_records WHERE visibility_scope='forensic_private' ORDER BY id")
        ->fetchAll(PDO::FETCH_ASSOC);
    $assistants = $pdo->query("SELECT a.medical_record_id,a.assistant_user_id,a.sort_order
        FROM medical_record_assistants a JOIN medical_records r ON r.id=a.medical_record_id
        WHERE r.visibility_scope='forensic_private' ORDER BY a.medical_record_id,a.sort_order,a.id")
        ->fetchAll(PDO::FETCH_ASSOC);
    $images = $pdo->query("SELECT i.medical_record_id,i.file_path,i.sort_order FROM medical_record_supporting_images i
        JOIN medical_records r ON r.id=i.medical_record_id WHERE r.visibility_scope='forensic_private'
        ORDER BY i.medical_record_id,i.sort_order,i.id")->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query("SELECT id,full_name,citizen_id,unit_code FROM user_rh")->fetchAll(PDO::FETCH_ASSOC);
    echo json_encode(compact('records', 'assistants', 'images', 'users'), JSON_THROW_ON_ERROR);
} finally {
    $pdo->rollBack();
}
