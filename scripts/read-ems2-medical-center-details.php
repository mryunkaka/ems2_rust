<?php
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') throw new RuntimeException('EMS2_SOURCE_ROOT required');
require $root . '/config/database.php';
require $root . '/config/medical_records_api.php';
$ids = json_decode(stream_get_contents(STDIN), true, 512, JSON_THROW_ON_ERROR);
if (!$ids || array_filter($ids, fn($id) => !is_int($id) || $id < 1)) exit(2);
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $q = $pdo->prepare("SELECT r.*, d.full_name AS doctor_name, d.position AS doctor_position, c.full_name AS created_by_name FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by WHERE r.id=? AND COALESCE(r.visibility_scope,'standard')='standard'");
    $a = $pdo->prepare("SELECT u.full_name,u.position FROM medical_record_assistants m JOIN user_rh u ON u.id=m.assistant_user_id WHERE m.medical_record_id=? ORDER BY m.sort_order,u.full_name");
    $fallback = $pdo->prepare("SELECT full_name,position FROM user_rh WHERE id=?");
    $out = [];
    foreach ($ids as $id) {
        $q->execute([$id]); $r=$q->fetch();
        if (!$r || ($r['source_provider'] ?? '') !== 'medical_center') throw new RuntimeException('Invalid source');
        $a->execute([$id]); $assistants=$a->fetchAll();
        if (!$assistants && !empty($r['assistant_id'])) {
            $fallback->execute([$r['assistant_id']]); $one=$fallback->fetch();
            if ($one) $assistants[]=$one;
        }
        $dpjp=ems_medical_center_decode_array($r['remote_dpjp_json'] ?? []);
        $remoteAssistants=ems_medical_center_decode_array($r['remote_assistants_json'] ?? []);
        $payload=ems_medical_center_decode_array($r['remote_payload_json'] ?? []);
        if ($payload && (ems_medical_center_person($dpjp)['name'] === '' || !$remoteAssistants)) {
            $normalized=ems_medical_center_normalize_record($payload,$pdo);
            if (ems_medical_center_person($dpjp)['name'] === '') $dpjp=ems_medical_center_decode_array($normalized['remote_dpjp_json'] ?? []);
            if (!$remoteAssistants) $remoteAssistants=ems_medical_center_decode_array($normalized['remote_assistants_json'] ?? []);
        }
        $doctor=($dpjp['local_name'] ?? '') ?: ($dpjp['name'] ?? '');
        $team=[];
        foreach ($remoteAssistants as $remoteAssistant) {
            if (is_array($remoteAssistant)) $team[]=['name'=>($remoteAssistant['local_name'] ?? '') ?: ($remoteAssistant['remote_name'] ?? $remoteAssistant['name'] ?? $remoteAssistant['full_name'] ?? $remoteAssistant['nama'] ?? '-'), 'citizen_id'=>$remoteAssistant['local_citizen_id'] ?? $remoteAssistant['staff_id'] ?? ''];
            else $team[]=['name'=>(string)$remoteAssistant,'citizen_id'=>''];
        }
        $details=ems_medical_center_decode_array($r['remote_medical_details_json'] ?? []);
        $creator=($r['created_by_name'] ?? '') ?: (ems_medical_center_person($payload['creator'] ?? ($details['creator'] ?? null))['name'] ?: ems_medical_center_person($details['tim']['first_responder'] ?? null)['name']);
        $out[]=['remote_doctor'=>$doctor,'remote_team'=>$team,'remote_creator'=>$creator,
            'medications'=>ems_medical_center_list_text($details['obat_obatan'] ?? ''),'id'=>$id,'code'=>$r['record_code'],'name'=>$r['patient_name'],
            'dob'=>$r['patient_dob'],'gender'=>$r['patient_gender'],'phone'=>$r['patient_phone'],
            'address'=>$r['patient_address'],'status'=>$r['patient_status'],
            'created'=>$r['created_at'],'updated'=>$r['updated_at'],'type'=>$r['operasi_type'],
            'operation'=>$r['jenis_operasi'] ?? '', 'remote'=>$r, 'doctor'=>$r['doctor_name'],
            'position'=>$r['doctor_position'],'creator'=>$r['created_by_name'],
            'assistants'=>$assistants,'report'=>$r['medical_result_html'],
            'ktp'=>!empty($r['ktp_file_path']),'support'=>!empty($r['mri_file_path'])];
    }
    $pdo->rollBack();
    echo json_encode($out, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $e) { if ($pdo->inTransaction()) $pdo->rollBack(); throw $e; }
