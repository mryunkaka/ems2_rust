<?php
// Read-only source search samples for cross-system parity checks.
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
require $root . '/config/document_library.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT title,tags,extracted_text FROM document_files WHERE unit_code='roxwood' AND extraction_status IN ('done','manual') ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    $queries = [];
    foreach ($rows as $row) {
        foreach (['title','tags','extracted_text'] as $field) {
            $words = preg_split('/\s+/u', trim((string)$row[$field]), -1, PREG_SPLIT_NO_EMPTY);
            if (!$words) continue;
            $query = mb_substr(implode(' ', array_slice($words, 0, $field === 'title' ? 3 : 4)), 0, 80);
            if (mb_strlen($query) >= 2) $queries[$query] = true;
        }
    }
    $out = [];
    foreach (array_keys($queries) as $query) {
        $matches = ems_document_search($pdo, 'roxwood', $query, 20);
        $out[] = ['query' => $query, 'ids' => array_map(static fn($row) => (int)$row['id'], $matches)];
    }
    $pdo->rollBack();
    echo json_encode($out, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    throw $error;
}
