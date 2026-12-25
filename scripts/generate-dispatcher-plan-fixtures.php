<?php
declare(strict_types=1);

$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
if ($root === '') {
    fwrite(STDERR, "EMS2_SOURCE_ROOT required\n");
    exit(1);
}
require $root . '/config/dispatcher.php';

$cases = [];
$positions = ['trainee', 'paramedic', 'co_asst', 'general_practitioner', 'specialist'];
for ($total = 0; $total <= 30; $total++) {
    for ($pattern = 0; $pattern < 5; $pattern++) {
        $medics = [];
        $lastDuty = [];
        for ($i = 0; $i < $total; $i++) {
            $position = match ($pattern) {
                0 => 'trainee',
                1 => 'paramedic',
                2 => $positions[$i % count($positions)],
                3 => $i < intdiv($total, 2) ? 'trainee' : 'specialist',
                default => $i % 3 === 0 ? 'general_practitioner' : 'trainee',
            };
            $id = $i + 1;
            $medics[] = ['id' => $id, 'name' => 'QA ' . $id, 'jabatan' => $position, 'position_code' => $position];
            $lastDuty[$id] = sprintf('2026-01-01 00:%02d:00', $i);
        }
        $plan = ems_dispatcher_build_generate_plan($medics, $lastDuty);
        $groups = [];
        foreach (['standby_resepsionis', 'bantu_igd', 'respon_lapangan'] as $status) {
            foreach ($plan[$status] as $team) {
                $groups[] = [$status, array_column($team, 'id')];
            }
        }
        $cases[] = ['positions' => array_column($medics, 'position_code'), 'groups' => $groups,
            'unassigned' => count($plan['unassigned'])];
    }
}
echo json_encode($cases, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES) . "\n";
