<?php
declare(strict_types=1);

$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    exit(1);
}
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $columns = [
        'medical_applicants' => 'id,ic_name,citizen_id,recruitment_type,target_role,ga_batch,motivation,work_principle,ic_phone',
        'user_rh' => 'id,full_name,citizen_id,unit_code',
        'interview_criteria' => 'id,code,recruitment_type',
        'applicant_interview_question_responses' => 'id,applicant_id,hr_id,question_key,question_category,criterion_code,question_text,good_answer_guide,bad_answer_guide,score,created_at,updated_at',
        'applicant_interview_scores' => 'id,applicant_id,hr_id,criteria_id,score,notes,created_at',
        'applicant_interview_results' => 'applicant_id',
        'applicant_final_decisions' => 'applicant_id',
    ];
    $data = [];
    foreach ($columns as $table => $fields) {
        $data[$table] = $pdo->query("SELECT $fields FROM `$table`")->fetchAll(PDO::FETCH_ASSOC);
    }
    $pdo->rollBack();
    echo json_encode($data, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) {
        $pdo->rollBack();
    }
    fwrite(STDERR, "Interview source audit failed\n");
    exit(1);
}
