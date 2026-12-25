<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root || !is_file($root . '/config/database.php')) {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/database.php';
require_once $root . '/config/helpers.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $sql = "SELECT r.id AS record_id, r.record_code, r.created_at, r.patient_name,
        r.patient_occupation, r.operasi_type, u.id AS user_id, u.full_name, u.position,
        u.unit_code, 'dpjp' AS role_key
        FROM medical_records r JOIN user_rh u ON u.id=r.doctor_id
        WHERE COALESCE(r.visibility_scope,'standard')='standard'
        UNION ALL
        SELECT r.id, r.record_code, r.created_at, r.patient_name, r.patient_occupation,
        r.operasi_type, u.id, u.full_name, u.position, u.unit_code, 'assistant'
        FROM medical_record_assistants a JOIN medical_records r ON r.id=a.medical_record_id
        JOIN user_rh u ON u.id=a.assistant_user_id
        WHERE COALESCE(r.visibility_scope,'standard')='standard'";
    $rows = $pdo->query($sql)->fetchAll(PDO::FETCH_ASSOC);
    $units = [];
    foreach ($rows as $row) {
        if (!ems_is_medical_position($row['position'])) continue;
        $unit = ems_normalize_unit_code($row['unit_code']);
        $id = (int)$row['user_id'];
        $record = (int)$row['record_id'];
        $code = trim((string)$row['record_code']) ?: 'MR-' . str_pad((string)$record, 6, '0', STR_PAD_LEFT);
        $name = trim((string)$row['full_name']);
        $position = ems_position_label($row['position']);
        $role = $row['role_key'] === 'dpjp' ? 'DPJP' : 'Asisten';
        $type = strtolower((string)$row['operasi_type']) === 'major' ? 'Mayor' : 'Minor';
        $patient = trim((string)$row['patient_name']);
        $occupation = trim((string)$row['patient_occupation']);
        $bucket = ($role === 'DPJP' ? 'dpjp_' : 'assistant_') . ($type === 'Mayor' ? 'major' : 'minor');
        if (!isset($units[$unit]['staff'][$id])) {
            $units[$unit]['staff'][$id] = ['name'=>$name,'position'=>$position,'dpjp_major'=>0,
                'dpjp_minor'=>0,'assistant_major'=>0,'assistant_minor'=>0,'keys'=>[]];
        }
        $units[$unit]['staff'][$id][$bucket]++;
        $units[$unit]['staff'][$id]['keys'][$record . ':' . $role] = true;
        $units[$unit]['details'][] = ['date'=>(string)$row['created_at'],'code'=>$code,'name'=>$name,
            'position'=>$position,'role'=>$role,'type'=>$type,'patient'=>$patient,
            'occupation'=>$occupation,'user_id'=>$id];
    }
    $result = [];
    foreach ($units as $unit => $data) {
        $staff = $data['staff'];
        uasort($staff, static function($a,$b) {
            $sum = static fn($s) => $s['dpjp_major']+$s['dpjp_minor']+$s['assistant_major']+$s['assistant_minor'];
            return ($sum($b) <=> $sum($a)) ?: strcmp($a['name'],$b['name']);
        });
        $summary = []; $summaryIds = [];
        foreach ($staff as $id => $s) {
            $dpjp = $s['dpjp_major']+$s['dpjp_minor'];
            $assist = $s['assistant_major']+$s['assistant_minor'];
            $summary[] = array_map('strval', [count($summary)+1,$s['name'],$s['position'],
                $s['dpjp_major'],$s['dpjp_minor'],$s['assistant_major'],$s['assistant_minor'],
                $dpjp,$assist,$dpjp+$assist,count($s['keys'])]);
            $summaryIds[] = (int)$id;
        }
        $details = $data['details'];
        usort($details, static fn($a,$b) => strcmp($b['date'],$a['date']) ?: strcmp($a['name'],$b['name'])
            ?: strcmp($a['role'],$b['role']) ?: strcmp($a['code'],$b['code']));
        $cells = []; $detailIds = []; $identities = [];
        foreach ($details as $i => $d) {
            try { $date = (new DateTime($d['date']))->format('d M Y H:i'); }
            catch (Throwable $e) { $date = $d['date'] ?: '-'; }
            $patient = $d['patient'] . ($d['occupation'] !== '' ? ' / ' . $d['occupation'] : '');
            $cells[] = [(string)($i+1),$date,$d['code'],$d['name'],$d['position'],$d['role'],$d['type'],$patient ?: '-'];
            $detailIds[] = $d['user_id'];
            $identities[] = ['code'=>$d['code'],'patient'=>$d['patient']];
        }
        $result[$unit] = ['summary'=>$summary,'details'=>$cells,'summary_ids'=>$summaryIds,
            'detail_user_ids'=>$detailIds,'identities'=>$identities];
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "EMS2 specialist operations export failed\n");
    exit(1);
}
