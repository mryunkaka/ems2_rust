<?php
$root = getenv('EMS2_SOURCE_ROOT');
if (!$root) exit(1);
require $root . '/config/database.php';
try {
    $pdo->exec('SET TRANSACTION READ ONLY');
    $pdo->beginTransaction();
    $query = $pdo->prepare("
      SELECT u.id, u.full_name, u.position, u.citizen_id, u.unit_code, u.updated_at,
        u.kode_nomor_induk_rs, u.tanggal_masuk, u.tanggal_lahir_ic, u.no_hp_ic,
        COALESCE(p.total,0) AS pharmacy_transactions, COALESCE(p.bonus,0) AS pharmacy_bonus_60,
        COALESCE(d.total,0) AS medical_transactions, COALESCE(d.minor_count,0) AS dpjp_minor,
        COALESCE(d.major_count,0) AS dpjp_major,
        COALESCE(a.minor_count,0) AS assistant_minor, COALESCE(a.major_count,0) AS assistant_major,
        COALESCE(c.total,0) AS leave_total, COALESCE(c.approved,0) AS leave_approved,
        COALESCE(c.pending,0) AS leave_pending, COALESCE(k.total,0) AS disciplinary_cases,
        COALESCE(k.points,0) AS disciplinary_points,
        u.is_active, u.cuti_status, u.cuti_start_date, u.cuti_end_date, u.resigned_at, u.resign_reason
      FROM user_rh u
      LEFT JOIN (SELECT medic_user_id, COUNT(*) total, FLOOR(SUM(price)*0.6) bonus
        FROM sales WHERE COALESCE(unit_code,'roxwood')='roxwood' GROUP BY medic_user_id) p ON p.medic_user_id=u.id
      LEFT JOIN (SELECT doctor_id, COUNT(*) total, SUM(operasi_type='minor') minor_count,
        SUM(operasi_type='major') major_count FROM medical_records
        WHERE COALESCE(visibility_scope,'standard')='standard' GROUP BY doctor_id) d ON d.doctor_id=u.id
      LEFT JOIN (SELECT a.assistant_user_id, SUM(r.operasi_type='minor') minor_count,
        SUM(r.operasi_type='major') major_count FROM medical_record_assistants a
        JOIN medical_records r ON r.id=a.medical_record_id
        WHERE COALESCE(r.visibility_scope,'standard')='standard' GROUP BY a.assistant_user_id) a ON a.assistant_user_id=u.id
      LEFT JOIN (SELECT user_id, COUNT(*) total, SUM(status='approved') approved, SUM(status='pending') pending
        FROM cuti_requests GROUP BY user_id) c ON c.user_id=u.id
      LEFT JOIN (SELECT subject_user_id, COUNT(*) total, SUM(total_points) points
        FROM disciplinary_cases GROUP BY subject_user_id) k ON k.subject_user_id=u.id
      WHERE u.position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
        AND COALESCE(u.unit_code,'roxwood')='roxwood'
    ");
    $query->execute();
    $rows = $query->fetchAll(PDO::FETCH_ASSOC);
    $users = $pdo->query("SELECT id,full_name,citizen_id,unit_code,position,
        kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh")->fetchAll(PDO::FETCH_ASSOC);
    $assignments = $pdo->query("
      SELECT r.id, r.record_code, r.doctor_id AS user_id, 'dpjp' AS role, r.operasi_type
        FROM medical_records r WHERE COALESCE(r.visibility_scope,'standard')='standard' AND r.doctor_id IS NOT NULL
      UNION ALL
      SELECT r.id, r.record_code, a.assistant_user_id AS user_id, 'assistant' AS role, r.operasi_type
        FROM medical_record_assistants a JOIN medical_records r ON r.id=a.medical_record_id
        WHERE COALESCE(r.visibility_scope,'standard')='standard'")->fetchAll(PDO::FETCH_ASSOC);
    $records = $pdo->query("SELECT id,record_code,patient_name,doctor_id,updated_at FROM medical_records
      WHERE COALESCE(visibility_scope,'standard')='standard'")->fetchAll(PDO::FETCH_ASSOC);
    $leaves = $pdo->query("SELECT id,user_id,status,request_code FROM cuti_requests")->fetchAll(PDO::FETCH_ASSOC);
    $cases = $pdo->query("SELECT id,case_code,subject_user_id,total_points FROM disciplinary_cases")->fetchAll(PDO::FETCH_ASSOC);
    $pdo->rollBack();
    echo json_encode(['roster' => $rows, 'users' => $users, 'assignments' => $assignments,
      'records' => $records, 'leaves' => $leaves, 'cases' => $cases], JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Source roster audit failed: " . get_class($error) . "\n");
    exit(1);
}
