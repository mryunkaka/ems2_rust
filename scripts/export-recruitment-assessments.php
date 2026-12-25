<?php
// Export the source question bank for the Rust application.
$root = rtrim($argv[1] ?? '', '/');
if ($root === '' || !is_file("$root/config/recruitment_profiles.php") || !is_file("$root/actions/ai_scoring_engine.php")) {
    fwrite(STDERR, "Usage: php scripts/export-recruitment-assessments.php /path/to/ems2\n");
    exit(1);
}
require "$root/config/recruitment_profiles.php";
require "$root/actions/ai_scoring_engine.php";
echo json_encode([
    'medical_questions' => ems_medical_candidate_questions(),
    'assistant_bank' => ems_assistant_manager_question_bank(),
    'medical_traits' => getTraitItems('medical_candidate'),
], JSON_UNESCAPED_UNICODE | JSON_PRETTY_PRINT | JSON_THROW_ON_ERROR);
