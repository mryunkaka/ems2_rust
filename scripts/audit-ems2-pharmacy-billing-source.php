<?php
// Read the source page's aggregate query without executing its request handlers.
$root = getenv('EMS2_SOURCE_ROOT');
$from = $argv[1] ?? '';
$to = $argv[2] ?? '';
$unit = $argv[3] ?? '';
foreach ([$from, $to] as $date) {
    $parsed = DateTimeImmutable::createFromFormat('!Y-m-d', $date);
    if (!$parsed || $parsed->format('Y-m-d') !== $date) {
        fwrite(STDERR, "Invalid date\n");
        exit(1);
    }
}
if (!$root || $from > $to || !in_array($unit, ['roxwood', 'alta'], true)) {
    fwrite(STDERR, "Invalid source configuration\n");
    exit(1);
}
$page = file_get_contents($root . '/dashboard/farmasi_billing_audit.php');
$start = strpos($page, '$suspiciousSql = "');
$end = $start === false ? false : strpos($page, '";', $start);
if ($start === false || $end === false) {
    fwrite(STDERR, "Source query not found\n");
    exit(1);
}
$sql = substr($page, $start + strlen('$suspiciousSql = "'), $end - $start - strlen('$suspiciousSql = "'));
$unitFilter = $unit === 'roxwood' ? 'AND (unit_code = ? OR unit_code IS NULL)' : 'AND unit_code = ?';
$sql = str_replace(['{$orderedWhere}', '{$batchWhere}'], [
    "s.created_at BETWEEN ? AND ? $unitFilter",
    "created_at BETWEEN ? AND ? $unitFilter",
], $sql);
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $params = ["$from 00:00:00", "$to 23:59:59", $unit];
    $statement = $pdo->prepare($sql);
    $statement->execute(array_merge($params, $params));
    $rows = $statement->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source billing query failed\n");
    exit(1);
}
