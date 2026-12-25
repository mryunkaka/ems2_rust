<?php
// Read-only source data for the local parity audit. Output is consumed by Python.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '' || !isset($argv[1])) exit(1);
$tables = json_decode($argv[1], true, 512, JSON_THROW_ON_ERROR);
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $result = [];
    foreach ($tables as $table => $columns) {
        foreach (array_merge([$table], $columns) as $identifier) {
            if (!preg_match('/^[a-z][a-z0-9_]*$/', $identifier)) throw new RuntimeException();
        }
        $fields = implode(',', array_map(fn($column) => "`{$column}`", $columns));
        $result[$table] = $pdo->query("SELECT {$fields} FROM `{$table}` ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source core data audit failed\n");
    exit(1);
}
