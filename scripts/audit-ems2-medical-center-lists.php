<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/medical_records_api.php';
$rows = json_decode(stream_get_contents(STDIN), true, 64, JSON_THROW_ON_ERROR);
$results = [];
foreach ($rows as $row) {
    $record = json_decode($row['remote_payload_json'], true, 64, JSON_THROW_ON_ERROR);
    $details = ems_medical_center_decode_array($record['medical_details'] ?? []);
    $sources = [$record, $details];
    foreach (['pasien', 'tindakan', 'anestesi', 'ttv', 'anamnesis', 'penunjang'] as $key) {
        $sources[] = ems_medical_center_decode_array($details[$key] ?? []);
    }
    $fields = [];
    foreach ([
        'remote_operation_steps' => ['langkah_tindakan', 'langkah_langkah_tindakan', 'operation_steps', 'steps'],
        'remote_preop_medications' => ['pra_operasi', 'obat_pra_operasi', 'preoperative_medications', 'preop_medications'],
        'remote_postop_medications' => ['pasca_operasi', 'obat_pasca_operasi', 'postoperative_medications', 'postop_medications'],
    ] as $column => $keys) {
        $value = null;
        foreach ($sources as $source) {
            $value = ems_medical_center_nested_value($source, $keys);
            if ($value !== null && $value !== '') {
                break;
            }
        }
        $fields[$column] = ems_medical_center_list_text($value);
    }
    $results[] = $fields;
}
echo json_encode($results, JSON_THROW_ON_ERROR);
