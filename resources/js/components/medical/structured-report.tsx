import { Card, CardContent } from '@/components/ui/card';

type ReportField = [string, string | null];

const sections = [
    {
        title: 'ANAMNESIS & RIWAYAT KESEHATAN',
        labels: ['Anamnesis / Keluhan Utama', 'Diagnosis Utama', 'Riwayat Penyakit Dahulu', 'Riwayat Penyakit Keluarga', 'Riwayat Alergi', 'Riwayat Pengobatan'],
        grid: ['Riwayat Penyakit Dahulu', 'Riwayat Penyakit Keluarga', 'Riwayat Alergi', 'Riwayat Pengobatan'],
    },
    {
        title: 'PEMERIKSAAN FISIK & TTV (TANDA VITAL)',
        labels: ['Keadaan Umum', 'Kesadaran / GCS', 'Tekanan Darah', 'Nadi', 'Respirasi (RR)', 'Suhu Body', 'Saturasi O2', 'Golongan Darah'],
        grid: ['Keadaan Umum', 'Kesadaran / GCS', 'Tekanan Darah', 'Nadi', 'Respirasi (RR)', 'Suhu Body', 'Saturasi O2', 'Golongan Darah'],
    },
    {
        title: 'TINDAKAN / OPERASI',
        labels: ['Nama Tindakan', 'Waktu Mulai', 'Waktu Selesai', 'Langkah-Langkah Tindakan', 'Hasil Operasi'],
        grid: ['Nama Tindakan', 'Waktu Mulai', 'Waktu Selesai'],
    },
    {
        title: 'MANAJEMEN ANESTESI & TABLE SCORE',
        labels: ['Jenis Anestesi', 'Petugas Anestesi', 'Obat Pra-Operasi', 'Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)', 'SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)'],
        grid: ['Jenis Anestesi', 'Petugas Anestesi'],
    },
    {
        title: 'PENUNJANG, OBAT & SARAN ANJURAN',
        labels: ['Hasil Laboratorium', 'Hasil Radiologi / X-Ray', 'Saran dan Anjuran Dokter', 'Obat-Obatan Post Operasi'],
        grid: [],
    },
];

function sourceLabel(label: string) {
    if (label === 'Suhu') return 'Suhu Body';
    if (label === 'Aldrete Score' || label === 'Score Pemulihan Pasca Anestesi (Aldrete Score)') {
        return 'SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)';
    }
    return label;
}

export function StructuredReport({ fields }: { fields: ReportField[] }) {
    const used = new Set<number>();
    const groups = sections.map(({ title, labels, grid }) => ({
        title,
        fields: labels.flatMap(label => fields.flatMap(([original, value], index) => {
            if (used.has(index) || sourceLabel(original) !== label) return [];
            used.add(index);
            return [{ label, value, index, inGrid: grid.includes(label) }];
        })),
    }));
    const remaining = fields.flatMap(([label, value], index) => used.has(index) ? [] : [{ label, value, index, inGrid: false }]);
    if (remaining.length) groups.push({ title: 'INFORMASI TAMBAHAN', fields: remaining });

    return <div className="mt-4 space-y-4">
        {groups.filter(group => group.fields.length).map(group => {
            const grid = group.fields.filter(field => field.inGrid);
            const blocks = group.fields.filter(field => !field.inGrid);
            const gridFirst = group.title !== 'ANAMNESIS & RIWAYAT KESEHATAN';
            const gridContent = grid.length > 0 && <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
                {grid.map(field => <ReportValue key={field.index} label={field.label} value={field.value} />)}
            </div>;
            return <Card key={group.title} className="gap-4 py-4">
                <CardContent className="space-y-4">
                    <h3 className="border-b pb-3 text-base font-semibold">{group.title}</h3>
                    {gridFirst && gridContent}
                    {blocks.map(field => <ReportValue key={field.index} label={field.label} value={field.value} />)}
                    {!gridFirst && gridContent}
                </CardContent>
            </Card>;
        })}
    </div>;
}

function ReportValue({ label, value }: { label: string; value: string | null }) {
    return <div className="min-w-0">
        <p className="text-muted-foreground text-sm">{label}</p>
        <p className="whitespace-pre-wrap break-words">{value?.trim() || '-'}</p>
    </div>;
}
