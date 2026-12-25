<?php
declare(strict_types=1);

$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    exit(1);
}
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $queries = [
        'users' => 'SELECT id,full_name,citizen_id,unit_code FROM user_rh',
        'conversations' => 'SELECT id,user_id,unit_code,title,status,created_at,updated_at,last_message_at FROM bot_conversations',
        'messages' => 'SELECT id,conversation_id,user_id,sender,content,reply_to_message_id,answer_source,expression_tag,created_at FROM bot_messages',
    ];
    $data = [];
    foreach ($queries as $key => $sql) {
        $data[$key] = $pdo->query($sql)->fetchAll(PDO::FETCH_ASSOC);
    }
    $pdo->rollBack();
    echo json_encode($data, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) {
        $pdo->rollBack();
    }
    fwrite(STDERR, "Roxy history source audit failed\n");
    exit(1);
}
