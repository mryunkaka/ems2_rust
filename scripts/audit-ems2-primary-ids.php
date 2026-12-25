<?php
// Read-only primary-key inventory. No row contents or credentials are printed.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $keys = $pdo->query("SELECT k.TABLE_NAME,k.COLUMN_NAME,c.DATA_TYPE
        FROM information_schema.KEY_COLUMN_USAGE k
        JOIN information_schema.COLUMNS c ON c.TABLE_SCHEMA=k.TABLE_SCHEMA
            AND c.TABLE_NAME=k.TABLE_NAME AND c.COLUMN_NAME=k.COLUMN_NAME
        WHERE k.TABLE_SCHEMA=DATABASE() AND k.CONSTRAINT_NAME='PRIMARY'
        ORDER BY k.TABLE_NAME,k.ORDINAL_POSITION")->fetchAll(PDO::FETCH_ASSOC);
    $tables = [];
    foreach ($keys as $key) $tables[$key['TABLE_NAME']][] = $key;
    $ids = [];
    foreach ($tables as $table => $columns) {
        if (!preg_match('/^[a-zA-Z0-9_]+$/', $table) || count($columns) !== 1
            || $columns[0]['COLUMN_NAME'] !== 'id'
            || !in_array($columns[0]['DATA_TYPE'], ['bigint','int','mediumint','smallint','tinyint'], true)) continue;
        $ids[$table] = array_map('strval', $pdo->query("SELECT id FROM `{$table}` ORDER BY id")->fetchAll(PDO::FETCH_COLUMN));
    }
    $pdo->rollBack();
    echo json_encode((object)$ids, JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source primary-key audit failed\n");
    exit(1);
}
