<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/medical_records_api.php';
$rows = json_decode(stream_get_contents(STDIN), true, 512, JSON_THROW_ON_ERROR);
$columns = [
    'patient_citizen_id', 'patient_dob', 'patient_gender', 'patient_blood_type',
    'patient_occupation', 'patient_phone', 'patient_address', 'patient_status',
    'remote_location', 'remote_diagnosis', 'remote_anamnesis', 'remote_past_medical_history',
    'remote_family_history', 'remote_allergy_history', 'remote_medication_history',
    'remote_general_condition', 'remote_gcs', 'remote_blood_pressure', 'remote_pulse',
    'remote_respiratory_rate', 'remote_temperature', 'remote_oxygen_saturation',
    'remote_operation_name', 'remote_operation_start_at', 'remote_operation_end_at',
    'remote_operation_steps', 'remote_operation_result', 'remote_anesthesia_type',
    'remote_anesthesia_officer', 'remote_preop_medications', 'remote_postop_medications',
    'remote_aldrete', 'remote_laboratory_result', 'remote_radiology_result',
    'remote_supporting_medications', 'remote_postop_advice',
];
$counts = array_fill_keys($columns, 0);
$supportingDifferences = [];
foreach ($rows as $row) {
    $payload = json_decode($row['remote_payload_json'], true, 512, JSON_THROW_ON_ERROR);
    $mapped = ems_medical_center_normalize_record($payload);
    $details = ems_medical_center_decode_array($row['remote_medical_details_json'] ?? []);
    $row['remote_supporting_medications'] = ems_medical_center_list_text($details['obat_obatan'] ?? '');
    foreach ($columns as $column) {
        if ((string) ($row[$column] ?? '') !== (string) ($mapped[$column] ?? '')) {
            $counts[$column]++;
            if ($column === 'remote_supporting_medications') {
                $local = (string) ($row[$column] ?? '');
                $source = (string) ($mapped[$column] ?? '');
                $localLines = explode("\n", $local);
                $sourceLines = explode("\n", $source);
                sort($localLines);
                sort($sourceLines);
                $reason = $local === '' ? 'local_empty' : ($source === '' ? 'source_empty' :
                    ($localLines === $sourceLines ? 'line_order' : 'different_content'));
                $supportingDifferences[$reason] = ($supportingDifferences[$reason] ?? 0) + 1;
            }
        }
    }
}
echo json_encode(['total' => count($rows), 'different' => $counts, 'supporting' => $supportingDifferences], JSON_THROW_ON_ERROR);
