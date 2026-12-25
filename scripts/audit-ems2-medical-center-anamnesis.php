<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/medical_records_api.php';
$rows = json_decode(stream_get_contents(STDIN), true, 64, JSON_THROW_ON_ERROR);
$result = [];
foreach ($rows as $row) {
    $record = json_decode($row['remote_payload_json'], true, 64, JSON_THROW_ON_ERROR);
    $details = ems_medical_center_decode_array($record['medical_details'] ?? []);
    $sources = [$record, $details];
    foreach (['pasien', 'tindakan', 'anestesi', 'ttv', 'anamnesis', 'penunjang'] as $key) {
        $sources[] = ems_medical_center_decode_array($details[$key] ?? []);
    }
    $value = '';
    foreach ($sources as $source) {
        $found = ems_medical_center_nested_value($source, [
            'anamnesis_keluhan', 'anamnesis', 'keluhan_utama', 'complaint', 'chief_complaint',
        ]);
        if ($found !== null && $found !== '') {
            $value = $found;
            break;
        }
    }
    $result[] = ($row['remote_anamnesis'] ?? '') === ems_medical_center_value_text($value);
}
echo json_encode($result, JSON_THROW_ON_ERROR);
