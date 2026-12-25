<?php
// Read-only source export for the snapshot audit. Output is intended for the audit process.
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    throw new RuntimeException('EMS2_SOURCE_ROOT required');
}
$unit = strtolower(trim((string) (getenv('EMS2_UNIT_CODE') ?: 'roxwood')));
if (!in_array($unit, ['roxwood', 'alta'], true)) {
    throw new RuntimeException('Invalid EMS2 unit');
}
require $root . '/config/database.php';
require $root . '/config/helpers.php';
require $root . '/config/medical_records_api.php';

$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $records = $pdo->query("
        SELECT r.*, d.full_name AS doctor_name, d.position AS doctor_position, d.citizen_id AS doctor_citizen_id,
               a.full_name AS assistant_name, a.citizen_id AS assistant_citizen_id,
               c.full_name AS created_by_name, c.citizen_id AS creator_citizen_id
        FROM medical_records r
        LEFT JOIN user_rh d ON d.id = r.doctor_id
        LEFT JOIN user_rh a ON a.id = r.assistant_id
        LEFT JOIN user_rh c ON c.id = r.created_by
        WHERE COALESCE(r.visibility_scope, 'standard') = 'standard'
          AND LOWER(COALESCE(d.unit_code, c.unit_code, 'roxwood')) = " . $pdo->quote($unit) . "
        ORDER BY r.id
    ")->fetchAll();

    $assistantNames = [];
    $assistantCitizens = [];
    $sourceUsers = [];
    foreach ($pdo->query("SELECT id,full_name,citizen_id FROM user_rh") as $user) {
        $sourceUsers[(int) $user['id']] = $user;
    }
    foreach ($pdo->query("
        SELECT m.medical_record_id, u.full_name, u.citizen_id
        FROM medical_record_assistants m
        JOIN user_rh u ON u.id = m.assistant_user_id
        ORDER BY m.medical_record_id, m.sort_order, u.full_name
    ") as $assistant) {
        $assistantNames[$assistant['medical_record_id']][] = $assistant['full_name'];
        $assistantCitizens[$assistant['medical_record_id']][$assistant['full_name']] = $assistant['citizen_id'];
    }

    $names = [];
    foreach ($records as $record) {
        foreach (['doctor_name', 'assistant_name', 'created_by_name'] as $key) {
            if (trim((string) $record[$key]) !== '') {
                $names[] = $record[$key];
            }
        }
    }
    $formatted = ems_medical_display_names_for_users($pdo, $names);
    $result = [];
    foreach ($records as $record) {
        foreach (['doctor_name', 'assistant_name', 'created_by_name'] as $key) {
            $record[$key] = $formatted[trim((string) $record[$key])] ?? $record[$key];
        }
        $remote = ($record['source_provider'] ?? '') === 'medical_center';
        if ($remote) {
            $payload = ems_medical_center_decode_array($record['remote_payload_json'] ?? []);
            if ($payload) {
                foreach (ems_medical_center_normalize_record($payload, $pdo) as $key => $value) {
                    if (in_array($key, ['remote_dpjp_json', 'remote_assistants_json'], true)) {
                        $current = ems_medical_center_decode_array($record[$key] ?? []);
                        $fallback = ems_medical_center_decode_array($value);
                        $hasCurrent = $key === 'remote_dpjp_json'
                            ? (($current['local_name'] ?? '') !== '' || ems_medical_center_person($current)['name'] !== '')
                            : (bool) array_filter($current, fn ($person) => is_array($person)
                                ? trim((string) ($person['local_name'] ?? $person['remote_name'] ?? $person['name'] ?? $person['full_name'] ?? '')) !== ''
                                : trim((string) $person) !== '');
                        if (!$hasCurrent && $fallback) {
                            $record[$key] = $value;
                        }
                    } elseif (($record[$key] ?? null) === null
                        || (is_string($record[$key]) && trim($record[$key]) === '')) {
                        $record[$key] = $value;
                    }
                }
            }
        }

        $dpjp = $remote ? ems_medical_center_decode_array($record['remote_dpjp_json'] ?? []) : [];
        $assistants = $remote ? ems_medical_center_decode_array($record['remote_assistants_json'] ?? []) : [];
        $names = [];
        foreach ($assistants as $assistant) {
            $name = is_array($assistant)
                ? (($assistant['local_name'] ?? '') ?: ($assistant['remote_name'] ?? $assistant['name']
                    ?? $assistant['full_name'] ?? $assistant['nama'] ?? '-'))
                : $assistant;
            if (trim((string) $name) !== '') {
                $names[] = trim((string) $name);
            }
            if (is_array($assistant) && !empty($assistant['local_id'])) {
                $user = $sourceUsers[(int) $assistant['local_id']] ?? null;
                $citizen = trim((string) ($assistant['local_citizen_id'] ?? ''));
                if ($user && $citizen !== '' && $citizen === trim((string) $user['citizen_id'])
                    && trim((string) $name) === trim((string) $user['full_name'])) {
                    $assistantCitizens[$record['id']][trim((string) $name)] = $citizen;
                }
            }
        }
        $details = $remote ? ems_medical_center_decode_array($record['remote_medical_details_json'] ?? []) : [];
        $payload = $remote ? ems_medical_center_decode_array($record['remote_payload_json'] ?? []) : [];
        $creator = $record['created_by_name'] ?: (ems_medical_center_person($payload['creator'] ?? null)['name']
            ?: ems_medical_center_person($details['tim']['first_responder'] ?? null)['name']);
        $doctor = $record['doctor_name'] ?: (($dpjp['local_name'] ?? '') ?: ($dpjp['name'] ?? '-'));
        $position = trim((string) ($record['doctor_position'] ?? '')) ?: '-';
        $assistant = $names ? implode(', ', $names)
            : (implode(', ', $assistantNames[$record['id']] ?? []) ?: ($record['assistant_name'] ?: '-'));
        $operation = match (strtolower(trim((string) $record['operasi_type']))) {
            'major' => 'Mayor',
            'minor' => 'Minor',
            default => '-',
        };
        if (trim((string) ($record['jenis_operasi'] ?? '')) !== '') {
            $operation .= ' ' . $record['jenis_operasi'];
        } elseif ($remote) {
            $operation .= ' -';
        }
        $fields = [];
        foreach ($record as $key => $value) {
            if ((str_starts_with($key, 'remote_') && !str_ends_with($key, '_json'))
                || in_array($key, ['patient_blood_type', 'medical_result_html'], true)) {
                $fields[$key] = $value;
            }
        }
        $result[] = [
            'id' => (int) $record['id'],
            'record_code' => $record['record_code'],
            'provider' => $record['source_provider'],
            'created_at' => $record['created_at'],
            'patient' => [
                $record['patient_name'], $record['patient_citizen_id'], $record['patient_dob'],
                $record['patient_gender'], $record['patient_phone'], $record['patient_address'], $record['patient_status'],
            ],
            'documents' => [
                'ktp' => $record['ktp_file_path'] ?? null,
                'images' => array_column(ems_get_medical_record_supporting_images(
                    $pdo, (int) $record['id'], $record['mri_file_path'] ?? null
                ), 'file_path'),
            ],
            'team' => array_values(array_filter([
                ['role' => 'Dokter DPJP', 'name' => $doctor, 'citizen_id' => $record['doctor_citizen_id']],
                ...array_map(fn ($name) => ['role' => 'Asisten Operasi', 'name' => $name,
                    'citizen_id' => $assistantCitizens[$record['id']][$name]
                        ?? (empty($names) && empty($assistantNames[$record['id']]) ? $record['assistant_citizen_id'] : null)],
                    $names ?: (($assistantNames[$record['id']] ?? []) ?: array_filter([$record['assistant_name']]))),
                ['role' => 'Diinput Oleh', 'name' => $creator, 'citizen_id' => $record['creator_citizen_id']],
            ], fn ($person) => trim((string) ($person['name'] ?? '')) !== '')),
            'cells' => [
                date('d/m/Y H:i', strtotime($record['created_at'])), $record['record_code'],
                $record['patient_name'], trim((string) $record['patient_occupation']) ?: '-',
                trim((string) $record['patient_citizen_id']) ?: '-',
                trim((string) $record['patient_gender']) ?: '-',
                trim($doctor . ' ' . $position), $assistant, ($creator ?: '-') . ' Input dokumen', $operation,
            ],
            'fields' => $fields,
        ];
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) {
        $pdo->rollBack();
    }
    throw $error;
}
