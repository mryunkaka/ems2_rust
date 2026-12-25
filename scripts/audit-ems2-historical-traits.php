<?php
// Read-only export for comparison. The caller must keep stdout private.
$root = rtrim(getenv('EMS2_SOURCE_ROOT') ?: '', '/');
if (!$root || !is_file("$root/config/database.php")) {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require "$root/config/database.php";
require "$root/config/recruitment_profiles.php";
require "$root/actions/ai_scoring_engine.php";

$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $rows = $pdo->query('SELECT a.*,r.answers_json,r.duration_seconds AS assessment_duration,
        ir.average_score AS interview_score,ir.ml_confidence AS interview_confidence,ir.is_locked AS interview_locked
        FROM medical_applicants a JOIN ai_test_results r ON r.applicant_id=a.id
        LEFT JOIN applicant_interview_results ir ON ir.applicant_id=a.id');
    while ($row = $rows->fetch(PDO::FETCH_ASSOC)) {
        $answers = json_decode((string) $row['answers_json'], true);
        if (!is_array($answers)) {
            continue;
        }
        $track = ems_normalize_recruitment_type($row['recruitment_type'] ?? null);
        $questions = ems_recruitment_questions_for_applicant($track, (int) $row['id']);
        $traits = $track === 'assistant_manager'
            ? ems_assistant_manager_trait_items(array_map('intval', array_keys($questions)))
            : getTraitItems($track);
        $scores = [];
        foreach ($traits as $trait => $items) {
            $scores[$trait] = calculateTraitScore($answers, $items);
        }
        $bias = detectResponseBias($answers, $traits);
        if ($track === 'assistant_manager') {
            $bias = array_values(array_unique(array_merge($bias, ems_assistant_manager_trap_flags($answers))));
        }
        $cross = crossValidateWithForm($scores, $row, $track);
        $decision = makeFinalDecision($scores, $bias, $cross, (int) ($row['assessment_duration'] ?? 0), $track);
        $decisionTraits = $track === 'assistant_manager'
            ? ems_assistant_manager_trait_items(array_map('intval', array_keys($answers)))
            : getTraitItems($track);
        $decisionScores = [];
        foreach ($decisionTraits as $trait => $items) {
            $decisionScores[$trait] = calculateTraitScore($answers, $items);
        }
        $decisionBias = detectResponseBias($answers, $decisionTraits);
        if ($track === 'assistant_manager') {
            $decisionBias = array_values(array_unique(array_merge($decisionBias, ems_assistant_manager_trap_flags($answers))));
        }
        $decisionCross = crossValidateWithForm($decisionScores, $row, $track);
        $decisionEvaluation = makeFinalDecision($decisionScores, $decisionBias, $decisionCross,
            (int) ($row['assessment_duration'] ?? 0), $track);
        $combined = null;
        if ((int) ($row['interview_locked'] ?? 0) === 1) {
            $combinedScore = round($decisionEvaluation['composite_score'] * 0.3
                + (float) $row['interview_score'] * 0.6 + (float) $row['interview_confidence'] * 0.1, 2);
            $combined = ['score' => $combinedScore, 'result' =>
                $combinedScore >= 70 && $decisionEvaluation['decision'] !== 'not_recommended' ? 'lolos' : 'tidak_lolos',
                'interview' => (float) $row['interview_score'], 'confidence' => (float) $row['interview_confidence']];
        }
        echo json_encode(['track' => $track, 'answers' => (object) $answers, 'order' => array_values($answers),
            'scores' => $scores, 'bias' => $bias, 'cross' => $cross, 'decision' => $decision['decision'],
            'total' => $decision['composite_score'],
            'narrative' => generatePsychologicalNarrative($scores, $decision, $track),
            'duration' => (int) ($row['assessment_duration'] ?? 0),
            'rule' => $row['rule_commitment'] ?? '', 'responsibility' => $row['other_city_responsibility'] ?? '-',
            'motivation' => $row['motivation'] ?? '',
            'decision_evaluation' => ['scores' => $decisionScores, 'bias' => $decisionBias,
                'cross' => $decisionCross, 'total' => $decisionEvaluation['composite_score'],
                'decision' => $decisionEvaluation['decision'], 'combined' => $combined]],
            JSON_THROW_ON_ERROR) . "\n";
    }
} finally {
    $pdo->rollBack();
}
