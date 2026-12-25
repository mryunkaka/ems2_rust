<?php
$root = getenv('EMS2_SOURCE_ROOT');
[$script, $unit, $start, $end] = $argv + [null, null, null, null];
if (!$root || !in_array($unit, ['roxwood', 'alta'], true) ||
    !preg_match('/^\d{4}-\d{2}-\d{2}$/', $start ?? '') ||
    !preg_match('/^\d{4}-\d{2}-\d{2}$/', $end ?? '') || $start > $end) {
    fwrite(STDERR, "Usage: EMS2_SOURCE_ROOT=... php audit-ems2-dashboard.php unit start end\n");
    exit(1);
}
require $root . '/config/database.php';
$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $params = [$unit, $start . ' 00:00:00', $end . ' 23:59:59'];
    $sales = $pdo->prepare("SELECT COUNT(DISTINCT medic_name),COUNT(DISTINCT TRIM(UPPER(consumer_name))),
        SUM(package_name='Paket A'),SUM(package_name='Paket B'),SUM(qty_bandage),SUM(qty_painkiller),
        SUM(qty_ifaks),COUNT(*),SUM(qty_bandage+qty_ifaks+qty_painkiller),SUM(price),SUM(price*0.4),SUM(price*0.6)
        FROM sales WHERE unit_code=? AND created_at BETWEEN ? AND ?");
    $sales->execute($params);
    $medical = $pdo->prepare("SELECT SUM(UPPER(medicine_usage) LIKE '%P3K%'),
        SUM(UPPER(medicine_usage) LIKE '%BANDAGE%'),SUM(UPPER(medicine_usage) LIKE '%GAUZE%'),
        SUM(UPPER(medicine_usage) LIKE '%IODINE%'),SUM(UPPER(medicine_usage) LIKE '%SYRINGE%'),
        SUM(operasi_tingkat='plastik'),SUM(operasi_tingkat='ringan'),SUM(operasi_tingkat='berat')
        FROM ems_sales WHERE unit_code=? AND created_at BETWEEN ? AND ?");
    $medical->execute($params);
    $result = ['pharmacy' => array_map(fn($v) => (int)round((float)$v), $sales->fetch(PDO::FETCH_NUM)),
        'medical' => array_map(fn($v) => (int)round((float)$v), $medical->fetch(PDO::FETCH_NUM))];
    if (in_array('--winners', $argv, true)) {
        date_default_timezone_set('Asia/Jakarta');
        $now = new DateTimeImmutable('now');
        $month = $now->modify('first day of this month')->setTime(0, 0);
        $monday = $now->modify('monday this week')->setTime(0, 0);
        $periods = [
            'monthly_current' => [$month, $month->modify('+1 month')],
            'monthly_last' => [$month->modify('-1 month'), $month],
            'top_earning' => [new DateTimeImmutable($start), (new DateTimeImmutable($end))->modify('+1 day')],
        ];
        for ($i = 3; $i >= 0; $i--) {
            $week = $monday->modify("-$i weeks");
            $periods['week:' . $week->format('Y-m-d')] = [$week, $week->modify('+1 week')];
        }
        $query = $pdo->prepare("SELECT MAX(medic_name) AS medic, SUM(price) AS total FROM sales
            WHERE unit_code=? AND created_at>=? AND created_at<? GROUP BY medic_user_id ORDER BY SUM(price) DESC");
        $result['winners'] = [];
        foreach ($periods as $key => [$from, $to]) {
            $query->execute([$unit, $from->format('Y-m-d H:i:s'), $to->format('Y-m-d H:i:s')]);
            $rows = $query->fetchAll(PDO::FETCH_ASSOC);
            $best = $rows ? (float)$rows[0]['total'] : 0;
            $names = [];
            foreach ($rows as $row) {
                if ((float)$row['total'] !== $best) break;
                $names[] = $row['medic'] ?? '-';
            }
            $result['winners'][$key] = ['names' => $names ?: ['-'], 'total' => $best];
        }
    }
    if (in_array('--weeks', $argv, true)) {
        date_default_timezone_set('Asia/Jakarta');
        $monday = (new DateTimeImmutable($end))->modify('monday this week')->setTime(0, 0);
        $income = $pdo->prepare("SELECT SUM(price) FROM sales WHERE unit_code=? AND created_at>=? AND created_at<?");
        $winner = $pdo->prepare("SELECT MAX(medic_name) AS medic_name,SUM(price) AS total FROM sales
            WHERE unit_code=? AND created_at>=? AND created_at<? GROUP BY medic_user_id ORDER BY SUM(price) DESC LIMIT 1");
        $result['weeks'] = [];
        for ($i = 3; $i >= 0; $i--) {
            $week = $monday->modify("-{$i} weeks");
            $next = $week->modify('+1 week');
            $params = [$unit, $week->format('Y-m-d H:i:s'), $next->format('Y-m-d H:i:s')];
            $income->execute($params);
            $total = (int)($income->fetchColumn() ?: 0);
            $winner->execute($params);
            $best = $winner->fetch(PDO::FETCH_ASSOC) ?: [];
            $result['weeks'][] = ['start' => $week->format('Y-m-d'), 'finish' => $week->modify('+6 days')->format('Y-m-d'),
                'income' => $total, 'winner' => $best['medic_name'] ?? null,
                'bonus' => (int)round((float)($best['total'] ?? 0) * 0.4)];
        }
    }
    $pdo->rollBack();
    echo json_encode($result, JSON_THROW_ON_ERROR);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) $pdo->rollBack();
    fwrite(STDERR, "Dashboard source audit failed\n");
    exit(1);
}
