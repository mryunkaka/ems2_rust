<?php
declare(strict_types=1);

if ($argc !== 2 || !is_file($argv[1] . '/config/database.php')) {
    exit(1);
}

require $argv[1] . '/config/database.php';
require_once $argv[1] . '/config/medical_records_api.php';
$rows = $pdo->query(
    "SELECT record_code,patient_name,remote_event_at AS event,
            remote_created_at AS created,remote_updated_at AS updated,remote_payload_json AS payload
            ,patient_dob AS dob,patient_gender AS gender,patient_blood_type AS blood,
            remote_location AS location,remote_operation_name AS operation,
            remote_diagnosis AS diagnosis,remote_anesthesia_type AS anesthesia,
            remote_sync_state AS state,medical_result_html AS report_html,
            patient_phone,patient_address,patient_status,remote_medical_details_json,
            remote_anamnesis,remote_diagnosis,remote_past_medical_history,remote_family_history,
            remote_allergy_history,remote_medication_history,remote_general_condition,remote_gcs,
            remote_blood_pressure,remote_pulse,remote_respiratory_rate,remote_temperature,
            remote_oxygen_saturation,remote_operation_name,remote_operation_start_at,remote_operation_end_at,
            remote_operation_steps,remote_operation_result,remote_anesthesia_type,remote_anesthesia_officer,
            remote_preop_medications,remote_postop_medications,remote_aldrete,remote_laboratory_result,
            remote_radiology_result,remote_postop_advice
     FROM medical_records
     WHERE source_provider='medical_center' AND source_hospital='roxwood'
       AND COALESCE(visibility_scope,'standard')='standard'
       AND remote_payload_json IS NOT NULL"
)->fetchAll(PDO::FETCH_ASSOC);
foreach ($rows as &$row) {
    $row['payload'] = json_decode($row['payload'], true, 512, JSON_THROW_ON_ERROR);
    $details = ems_medical_center_decode_array($row['remote_medical_details_json'] ?? []);
    $row['medications'] = ems_medical_center_list_text($details['obat_obatan'] ?? '');
    unset($row['remote_medical_details_json']);
}
unset($row);
echo json_encode($rows, JSON_THROW_ON_ERROR);
