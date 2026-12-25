<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root || !is_file($root . '/config/database.php')) exit(1);
require $root . '/config/database.php';
require $root . '/helpers/user_docs_helper.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query("SELECT id,full_name,batch,position,role,division,unit_code,tanggal_masuk,
      no_hp_ic,is_active,resigned_at,last_farmasi_web_login_at,file_ktp,file_sim,file_kta,file_skb,
      sertifikat_heli,sertifikat_operasi,dokumen_lainnya FROM user_rh ORDER BY id")->fetchAll(PDO::FETCH_ASSOC);
    foreach ($rows as &$row) {
        foreach (['file_ktp','file_sim','file_kta','file_skb','sertifikat_heli','sertifikat_operasi'] as $field) {
            $row[$field] = empty($row[$field]) ? null : '1';
        }
        $docs = [];
        foreach (parseAcademyDocs($row['dokumen_lainnya']) as $doc) {
            $docs[] = ['name' => $doc['name'], 'path' => '1'];
        }
        $row['dokumen_lainnya'] = json_encode($docs, JSON_THROW_ON_ERROR);
    }
    unset($row);
    $pdo->rollBack();
    echo json_encode($rows, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 user export failed\n");
    exit(1);
}
