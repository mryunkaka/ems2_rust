<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') { fwrite(STDERR, "EMS2_SOURCE_ROOT required\n"); exit(1); }
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $institutions = [];
    foreach ($pdo->query("SELECT id,institution_name,unit_code FROM general_affair_cooperations") as $row) {
        $institutions[(int) $row['id']] = $row;
    }
    $rows = $pdo->query("SELECT r.id,r.file_code,r.title,r.document_date,r.document_time,r.status,
        r.description,r.keywords,r.paid_at,r.created_by,r.paid_by,
        creator.full_name AS creator_name,creator.citizen_id AS creator_citizen,
        payer.full_name AS payer_name,payer.citizen_id AS payer_citizen,
        (SELECT a.file_path FROM secretary_file_record_attachments a
         WHERE a.record_id=r.id AND a.file_name='KTA' ORDER BY a.sort_order,a.id LIMIT 1) AS kta_path
        FROM secretary_file_records r
        LEFT JOIN user_rh creator ON creator.id=r.created_by
        LEFT JOIN user_rh payer ON payer.id=r.paid_by
        WHERE r.file_category='cooperation' AND r.keywords LIKE '%ga_cooperation_input%'
        ORDER BY r.id")->fetchAll(PDO::FETCH_ASSOC);
    $result = [];
    foreach ($rows as $row) {
        $tags = explode(',', (string) $row['keywords']);
        if (!in_array('ga_cooperation_input', $tags, true)) continue;
        $institution = null;
        foreach ($tags as $tag) {
            if (preg_match('/^cooperation_id:([1-9][0-9]*)$/', $tag, $match)) {
                if ($institution !== null) throw new RuntimeException('Duplicate institution tag');
                $institution = $institutions[(int) $match[1]] ?? null;
            }
        }
        if (!$institution) throw new RuntimeException('Institution mapping missing');
        $row['institution'] = $institution['institution_name'];
        $row['unit'] = strtolower(trim((string) ($institution['unit_code'] ?: 'roxwood')));
        unset($row['keywords']);
        $result[] = $row;
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Cooperation input export failed\n"); exit(1);
}
