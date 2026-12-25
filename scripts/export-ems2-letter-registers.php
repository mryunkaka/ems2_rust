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
    $result = [];
    foreach (['incoming_letters', 'outgoing_letters', 'meeting_minutes', 'secretary_file_records',
              'secretary_visit_agendas', 'secretary_internal_coordinations', 'secretary_confidential_letters',
              'incoming_letter_attachments', 'outgoing_letter_attachments', 'meeting_minutes_attachments',
              'secretary_file_record_attachments', 'secretary_visit_agenda_attachments',
              'secretary_internal_coordination_attachments', 'secretary_confidential_letter_attachments'] as $table) {
        $result[$table] = $pdo->query("SELECT * FROM $table ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 letter register export failed\n");
    exit(1);
}
