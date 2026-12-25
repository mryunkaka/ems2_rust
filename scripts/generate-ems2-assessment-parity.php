<?php
// Generate synthetic scoring fixtures using the EMS2 implementation.
$root = rtrim(getenv('EMS2_SOURCE_ROOT') ?: '', '/');
if (!$root || !is_file("$root/actions/ai_scoring_engine.php")) {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require "$root/config/recruitment_profiles.php";
require "$root/actions/ai_scoring_engine.php";

$cases = [];
$durations = [0, 44, 45, 59, 60, 74, 75, 89, 90, 104, 105, 179, 180, 239, 240, 299, 300, 419, 420, 600, 2400, 2401, 5400, 5401];
foreach ([false, true] as $assistant) {
    $profile = $assistant ? 'assistant_manager' : 'medical_candidate';
    foreach ($durations as $index => $duration) {
        foreach (['random', 'favorable', 'unfavorable', 'runs'] as $pattern) {
            $applicant = 1000 + $index;
            $questions = ems_recruitment_questions_for_applicant($profile, $applicant);
            $ids = array_map('intval', array_keys($questions));
            $traits = $assistant ? ems_assistant_manager_trait_items($ids) : getTraitItems($profile);
            $directions = [];
            foreach ($traits as $items) {
                foreach ($items as $id => $item) {
                    $directions[$id] = $item['direction'];
                }
            }
            $answers = [];
            foreach ($ids as $position => $id) {
                $bit = hexdec(substr(hash('sha256', "$applicant:$id"), 0, 2)) % 2;
                $yes = match ($pattern) {
                    'favorable' => ($directions[$id] ?? 'normal') !== 'reverse',
                    'unfavorable' => ($directions[$id] ?? 'normal') === 'reverse',
                    'runs' => $position % 30 < 25,
                    default => $bit === 1,
                };
                $answers[$id] = $yes ? 'ya' : 'tidak';
            }
            $form = [
                'rule_commitment' => $index % 2 ? 'ya' : 'tidak',
                'other_city_responsibility' => $index % 3 ? 'Instansi lain' : '-',
                'motivation' => $index % 2 ? 'jangka panjang' : '',
            ];
            $scores = [];
            foreach ($traits as $trait => $items) {
                $scores[$trait] = calculateTraitScore($answers, $items);
            }
            $bias = detectResponseBias($answers, $traits);
            if ($assistant) {
                $bias = array_values(array_unique(array_merge($bias, ems_assistant_manager_trap_flags($answers))));
            }
            $cross = crossValidateWithForm($scores, $form, $profile);
            $decision = makeFinalDecision($scores, $bias, $cross, $duration, $profile);
            $cases[] = [
                'assistant' => $assistant, 'applicant' => $applicant, 'ids' => $ids,
                'answers' => $answers, 'duration' => $duration, 'form' => $form,
                'scores' => array_map(static fn($score) => $score['score'], $scores),
                'bias' => $bias, 'cross' => $cross, 'total' => $decision['composite_score'],
                'decision' => $decision['decision'],
                'narrative' => generatePsychologicalNarrative($scores, $decision, $profile),
            ];
        }
    }
}
echo json_encode($cases, JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR);
