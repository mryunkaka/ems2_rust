<?php
// Read-only schema inventory. Row counts are optional.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $columns = $pdo->query("SELECT TABLE_NAME,COLUMN_NAME,DATA_TYPE,COLUMN_TYPE,IS_NULLABLE,CHARACTER_MAXIMUM_LENGTH,
        COLUMN_DEFAULT,EXTRA,NUMERIC_PRECISION,NUMERIC_SCALE,DATETIME_PRECISION
        FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE()
        ORDER BY TABLE_NAME,ORDINAL_POSITION")->fetchAll(PDO::FETCH_ASSOC);
    $foreignKeys = $pdo->query("SELECT k.TABLE_NAME,k.CONSTRAINT_NAME,k.COLUMN_NAME,
        k.REFERENCED_TABLE_NAME,k.REFERENCED_COLUMN_NAME,r.UPDATE_RULE,r.DELETE_RULE
        FROM information_schema.KEY_COLUMN_USAGE k
        JOIN information_schema.REFERENTIAL_CONSTRAINTS r
          ON r.CONSTRAINT_SCHEMA=k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME=k.CONSTRAINT_NAME
          AND r.TABLE_NAME=k.TABLE_NAME
        WHERE k.TABLE_SCHEMA=DATABASE() AND k.REFERENCED_TABLE_NAME IS NOT NULL
        ORDER BY k.TABLE_NAME,k.CONSTRAINT_NAME,k.ORDINAL_POSITION")->fetchAll(PDO::FETCH_ASSOC);
    $uniqueIndexes = $pdo->query("SELECT TABLE_NAME,INDEX_NAME,COLUMN_NAME,SUB_PART
        FROM information_schema.STATISTICS WHERE TABLE_SCHEMA=DATABASE() AND NON_UNIQUE=0
        ORDER BY TABLE_NAME,INDEX_NAME,SEQ_IN_INDEX")->fetchAll(PDO::FETCH_ASSOC);
    $counts = [];
    if (in_array('--counts', $argv, true)) {
        foreach (array_unique(array_column($columns, 'TABLE_NAME')) as $table) {
            if (!preg_match('/^[a-zA-Z0-9_]+$/', $table)) continue;
            $counts[$table] = (int) $pdo->query("SELECT COUNT(*) FROM `{$table}`")->fetchColumn();
        }
    }
    $pdo->rollBack();
    echo json_encode(['columns'=>$columns,'foreign_keys'=>$foreignKeys,'unique_indexes'=>$uniqueIndexes,
        'counts'=>(object)$counts], JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source schema audit failed\n");
    exit(1);
}
