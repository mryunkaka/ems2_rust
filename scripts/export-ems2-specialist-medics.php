<?php
// Read-only export using the EMS2 Specialist Medical Staff workbook formatting rules.
date_default_timezone_set('Asia/Jakarta');
$root = rtrim((string) getenv('EMS2_SOURCE_ROOT'), '/');
$unit = $argv[1] ?? '';
if ($root === '' || !in_array($unit, ['roxwood', 'alta'], true)) {
    throw new RuntimeException('EMS2_SOURCE_ROOT and a valid unit are required');
}
require $root . '/config/database.php';
require $root . '/config/helpers.php';
require $root . '/helpers/user_docs_helper.php';

function specialistExportStatusMeta(array $user): array
{
    $cutiPeriodStatus = get_cuti_period_status(
        $user['cuti_start_date'] ?? null,
        $user['cuti_end_date'] ?? null,
        $user['cuti_status'] ?? null
    );

    if ((int)($user['is_active'] ?? 0) !== 1) {
        $hasResigned = !empty($user['resigned_at']) || trim((string)($user['resign_reason'] ?? '')) !== '';
        return [
            'label' => $hasResigned ? 'Resigned' : 'Inactive',
            'tone' => 'danger',
        ];
    }

    if ($cutiPeriodStatus === 'active') {
        return ['label' => 'On Leave', 'tone' => 'warning'];
    }

    if ($cutiPeriodStatus === 'scheduled') {
        return ['label' => 'Scheduled Leave', 'tone' => 'info'];
    }

    return ['label' => 'Available', 'tone' => 'success'];
}

function specialistExportPromotionDate(array $user): ?string
{
    $position = ems_normalize_position($user['position'] ?? '');

    return match ($position) {
        'paramedic' => trim((string)($user['tanggal_naik_paramedic'] ?? '')) ?: trim((string)($user['tanggal_masuk'] ?? '')),
        'co_asst' => trim((string)($user['tanggal_naik_co_asst'] ?? '')) ?: trim((string)($user['tanggal_naik_paramedic'] ?? '')) ?: trim((string)($user['tanggal_masuk'] ?? '')),
        'general_practitioner' => trim((string)($user['tanggal_naik_dokter'] ?? '')) ?: trim((string)($user['tanggal_naik_co_asst'] ?? '')) ?: trim((string)($user['tanggal_masuk'] ?? '')),
        'specialist' => trim((string)($user['tanggal_naik_dokter_spesialis'] ?? '')) ?: trim((string)($user['tanggal_naik_dokter'] ?? '')) ?: trim((string)($user['tanggal_masuk'] ?? '')),
        default => trim((string)($user['tanggal_masuk'] ?? '')),
    };
}

function specialistExportTenureDays(?string $date): int
{
    if (!$date) {
        return 0;
    }

    try {
        $start = new DateTime($date);
        $today = new DateTime('today');
        if ($start > $today) {
            return 0;
        }

        return (int)$start->diff($today)->days;
    } catch (Throwable $e) {
        return 0;
    }
}

function specialistExportDocuments(array $user): array
{
    $docs = [
        'KTP' => $user['file_ktp'] ?? null,
        'SKB' => $user['file_skb'] ?? null,
        'SIM' => $user['file_sim'] ?? null,
        'KTA' => $user['file_kta'] ?? null,
        'HELI' => $user['sertifikat_heli'] ?? null,
        'Operasi' => $user['sertifikat_operasi'] ?? null,
        'Sertifikat Pelatihan' => $user['sertifikat_pelatihan'] ?? null,
        'Sertifikat Visum' => $user['file_visum'] ?? null,
        'Operasi Plastik' => $user['sertifikat_operasi_plastik'] ?? null,
        'Operasi Kecil' => $user['sertifikat_operasi_kecil'] ?? null,
        'Operasi Besar' => $user['sertifikat_operasi_besar'] ?? null,
        'Class Paramedic' => $user['sertifikat_class_paramedic'] ?? null,
        'Class Co. Asst' => $user['sertifikat_class_co_asst'] ?? null,
    ];

    $references = [];
    foreach ($docs as $label => $path) {
        if (trim((string)$path) !== '') {
            $references[] = ['label' => $label, 'path' => trim((string)$path)];
        }
    }

    $academyDocs = ensureAcademyDocIds(parseAcademyDocs($user['dokumen_lainnya'] ?? ''));
    foreach ($academyDocs as $ad) {
        $label = trim((string)($ad['name'] ?? 'File Lainnya'));
        if ($label !== '' && trim((string)($ad['path'] ?? '')) !== '') {
            $references[] = ['label' => $label, 'path' => trim((string)$ad['path'])];
        }
    }

    return $references;
}

function specialistExportDocList(array $user): string
{
    $labels = array_column(specialistExportDocuments($user), 'label');
    return $labels === [] ? '-' : implode(', ', $labels);
}

function specialistExportCertificateRequirements(array $user): array
{
    $position = ems_normalize_position($user['position'] ?? '');

    $requirements = [
        'file_ktp' => 'KTP',
        'file_kta' => 'KTA',
        'file_skb' => 'SKB',
    ];

    if (in_array($position, ['paramedic', 'co_asst', 'general_practitioner', 'specialist'], true)) {
        $requirements['sertifikat_class_paramedic'] = 'Class Paramedic';
    }

    if (in_array($position, ['co_asst', 'general_practitioner', 'specialist'], true)) {
        $requirements['sertifikat_class_co_asst'] = 'Class Co. Asst';
    }

    if (in_array($position, ['general_practitioner', 'specialist'], true)) {
        $requirements['sertifikat_operasi_kecil'] = 'Operasi Kecil';
    }

    if ($position === 'specialist') {
        $requirements['sertifikat_operasi_besar'] = 'Operasi Besar';
        $requirements['sertifikat_operasi_plastik'] = 'Operasi Plastik';
        $requirements['file_visum'] = 'Sertifikat Visum';
    }

    return $requirements;
}

function specialistExportCertificateSummary(array $user): string
{
    $requirements = specialistExportCertificateRequirements($user);
    $missing = [];

    foreach ($requirements as $field => $label) {
        if (trim((string)($user[$field] ?? '')) === '') {
            $missing[] = $label;
        }
    }

    return $missing === [] ? 'Lengkap' : 'Belum Lengkap: ' . implode(', ', $missing);
}


$pdo->exec('SET TRANSACTION READ ONLY');
$pdo->beginTransaction();
try {
    $stmt = $pdo->prepare("
        SELECT * FROM user_rh
        WHERE position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
          AND COALESCE(unit_code,'roxwood') = ?
        ORDER BY is_active DESC, full_name ASC
    ");
    $stmt->execute([$unit]);
    $records = [];
    foreach ($stmt as $index => $row) {
        $date = specialistExportPromotionDate($row);
        $status = specialistExportStatusMeta($row)['label'];
        $tenure = specialistExportTenureDays($date);
        $value = static fn ($key) => trim((string) ($row[$key] ?? '')) !== '' ? (string) $row[$key] : '-';
        $cells = [
            (string) ($index + 1), (string) $row['full_name'], $value('kode_nomor_induk_rs'),
            $value('citizen_id'), $value('no_hp_ic'), $value('jenis_kelamin'),
            ems_position_label((string) $row['position']),
            !empty($row['batch']) ? 'Batch ' . (int) $row['batch'] : 'Tanpa Batch',
            $status, $date ? formatTanggalIndo($date) : '-', (string) $tenure,
            specialistExportCertificateSummary($row), specialistExportDocList($row),
        ];
        $records[] = [
            'unit_code' => $unit, 'source_row' => $index + 1, 'full_name' => $row['full_name'],
            'citizen_id' => $cells[3] === '-' ? null : $cells[3],
            'phone' => $cells[4] === '-' ? null : $cells[4],
            'gender' => $cells[5] === '-' ? null : $cells[5],
            'position' => $row['position'], 'batch' => !empty($row['batch']) ? (int) $row['batch'] : null,
            'status' => match ($status) {
                'Resigned' => 'Resign', 'Inactive' => 'Tidak Aktif',
                'On Leave' => 'Cuti', 'Scheduled Leave' => 'Cuti', default => $status,
            },
            'joined' => $date ?: null, 'tenure' => $tenure, 'documents' => $cells[12],
            'export_cells' => $cells, 'document_references' => specialistExportDocuments($row),
        ];
    }
    $pdo->rollBack();
    echo json_encode($records, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
} catch (Throwable $error) {
    if ($pdo->inTransaction()) {
        $pdo->rollBack();
    }
    throw $error;
}
