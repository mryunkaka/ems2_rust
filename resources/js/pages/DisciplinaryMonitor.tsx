import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head } from '@inertiajs/react';
import { useState } from 'react';
import { AttachmentPreview } from '@/components/attachment-preview';
import { AppShell } from '@/components/app-shell/app-shell';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Indication = { code: string; name: string; description: string | null; points: number; tolerance: string };
type Attachment = { id: number; name: string | null; available: boolean };
type CaseItem = { name: string; points: number; tolerance: string; notes: string | null; description: string | null };
type Case = { id: number; code: string; name: string; date: string; summary: string | null; status: string; points: number; items: CaseItem[];
    creator: string; tolerable_count: number; non_tolerable_count: number; tolerance: string | null; letter_status: string | null; attachments: Attachment[] };
type Reduction = { kind: string; points: number; date: string; created: string; notes: string | null; medical_record_id: number | null;
    creator: string; case_code: string | null; case_name: string | null };
type Letter = { id: number; code: string; kind: string; title: string; issued: string; effective: string | null; notes: string | null;
    creator: string; case_code: string; case_name: string; attachments: Attachment[] };
type Props = { name: string; indications: Indication[]; cases: Case[]; reductions: Reduction[]; letters: Letter[];
    total_points: number; reduced_points: number; active_points: number; recommendation: string };

const toleranceLabel = (value: string | null) => value === 'non_tolerable' ? 'Tidak Ditoleransi' : value === 'mixed' ? 'Campuran' : value === 'tolerable' ? 'Masih Ditoleransi' : '—';
const letterStatus = (value: string | null) => ({ not_needed: 'Tidak Diperlukan', pending: 'Belum Dibuat', issued: 'Sudah Dibuat' }[value ?? ''] ?? '—');
const reductionLabel = (value: string) => ({ social_service: 'Kegiatan sosial', assistant_minor: 'Asisten tindakan minor',
    assistant_major: 'Asisten tindakan mayor', dpjp_minor: 'DPJP operasi minor', dpjp_major: 'DPJP operasi mayor' }[value] ?? value);
const dateLabel = (value: string) => {
    const date = new Date(value.replace(' ', 'T'));
    return Number.isNaN(date.getTime()) ? value : new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'long', year: 'numeric' }).format(date);
};
function Attachments({ files, kind }: { files: Attachment[]; kind: 'case' | 'letter' }) {
    return <div className="flex flex-wrap gap-2 text-sm">{files.length ? files.map(file => file.available
        ? <AttachmentPreview key={file.id} name={file.name ?? 'Lampiran'} url={`/dashboard/disciplinary-preview/${kind}/${file.id}`} />
        : <span key={file.id} className="text-muted-foreground">{file.name ?? 'Lampiran'} · arsip belum tersedia</span>) : <span>—</span>}</div>;
}

export default function DisciplinaryMonitor({ name, indications, cases, reductions, letters, total_points, reduced_points, active_points, recommendation }: Props) {
    const [search, setSearch] = useState('');
    const [filter, setFilter] = useState('all');
    const filtered = indications.filter(i => (filter === 'all' || i.tolerance === filter) &&
        [i.name, i.code, i.description].some(v => v?.toLowerCase().includes(search.trim().toLowerCase())));
    const casesView = useSearchableTable(cases, {
        Kasus: c => c.name, Tanggal: c => c.date, Poin: c => c.points,
    }, 'Cari kasus, indikasi, atau catatan', c => [c.code, c.creator, c.summary, ...c.items.flatMap(i => [i.name, i.notes])], {key: 'Tanggal', descending: true});
    const reductionsView = useSearchableTable(reductions, {
        Kegiatan: r => reductionLabel(r.kind), Tanggal: r => r.date, Poin: r => r.points,
    }, 'Cari kegiatan atau kasus', r => [r.case_code, r.case_name, r.creator, r.notes], {key: 'Tanggal', descending: true});
    const lettersView = useSearchableTable(letters, {
        Judul: l => l.title, Tanggal: l => l.issued, Jenis: l => l.kind,
    }, 'Cari surat atau kasus', l => [l.code, l.case_code, l.case_name, l.creator, l.notes], {key: 'Tanggal', descending: true});
    const stats = [['Total Kasus', cases.length], ['Total Poin Pelanggaran', total_points],
        ['Total Pengurangan Poin', reduced_points], ['Poin Aktif Saat Ini', active_points]];
    return <><Head title="Disciplinary Monitor" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">My Disciplinary Monitor</h1>
            <p className="text-muted-foreground text-sm">Riwayat pelanggaran, pengurangan poin, dan surat peringatan pribadi.</p></header>
        <Card><CardContent><h2 className="font-semibold">Akses Data · {name}</h2></CardContent>
            <CardContent><div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{stats.map(([label, value]) =>
                <div key={label} className="bg-muted rounded-xl p-3"><p className="text-muted-foreground text-sm">{label}</p>
                    <p className="text-2xl font-semibold">{value}</p>
                    {label === 'Poin Aktif Saat Ini' && <p className="text-muted-foreground text-sm">{recommendation}</p>}</div>)}</div></CardContent></Card>
        <Card><CardContent><h2 className="font-semibold">Daftar Poin Pelanggaran</h2></CardContent><CardContent className="space-y-4">
            <div className="flex flex-col gap-2 sm:flex-row"><Input placeholder="Cari pasal atau pelanggaran" value={search} onChange={e => setSearch(e.target.value)} />
                <FormSelect aria-label="Jenis toleransi" className={nativeSelectClass()} value={filter} onValueChange={selectedValue => setFilter(selectedValue)}>
                    <option value="all">Semua toleransi</option><option value="tolerable">Masih Ditoleransi</option><option value="non_tolerable">Tidak Ditoleransi</option>
                </FormSelect></div>
            <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">{filtered.map(i => <div key={i.code} className="border-border min-w-0 rounded-xl border p-4">
                <div className="mb-2 flex flex-wrap items-center gap-2"><span className={i.tolerance === 'non_tolerable' ? 'rounded-full bg-red-100 px-2 py-1 text-xs text-red-800' : 'rounded-full bg-orange-100 px-2 py-1 text-xs text-orange-800'}>{toleranceLabel(i.tolerance)}</span>
                    <span className="text-muted-foreground text-xs">{i.points} poin</span></div>
                <p className="font-semibold">{i.name}</p><p className="text-muted-foreground text-xs">{i.code}</p>
                {i.description && <p className="mt-2 whitespace-pre-line text-sm">{i.description}</p>}
            </div>)}</div>{!filtered.length && <p className="text-muted-foreground">Tidak ada hasil.</p>}
        </CardContent></Card>
        <Card><CardContent><h2 className="font-semibold">Riwayat Kasus Penambah Poin</h2></CardContent><CardContent className="space-y-3">
            {casesView.controls}{casesView.sortControls}
            {casesView.total === 0 && cases.length > 0 && <p>Tidak ada hasil.</p>}
            {casesView.rows.map(c => <details key={c.id} className="border-border rounded-xl border p-4"><summary className="cursor-pointer font-medium">{c.name} · {c.points} poin · {c.date}</summary>
                <p className="text-muted-foreground text-sm">{c.code} · {dateLabel(c.date)} · Diinput oleh: {c.creator}</p>
                {c.summary && <p className="mt-2 whitespace-pre-line text-sm">{c.summary}</p>}
                <p className="mt-2 text-sm">Toleran: {c.tolerable_count} · Tidak toleran: {c.non_tolerable_count} · {toleranceLabel(c.tolerance)}</p>
                <p className="text-sm">Surat: {letterStatus(c.letter_status)}</p>
                <ul className="mt-2 list-disc pl-5 text-sm">{c.items.map((i, n) => <li key={n}><strong>{i.name}</strong> · {i.points} poin · {toleranceLabel(i.tolerance)}
                    {i.description && <p className="text-muted-foreground">{i.description}</p>}{i.notes && <p>Catatan: {i.notes}</p>}</li>)}</ul>
                <p className="mt-2 text-sm font-medium">Lampiran</p><Attachments files={c.attachments} kind="case" />
            </details>)}{!cases.length && <p className="text-muted-foreground">Belum ada kasus Komdis yang tercatat untuk akun Anda.</p>}
        </CardContent></Card>
        <Card><CardContent><h2 className="font-semibold">Riwayat Pengurangan Poin</h2></CardContent><CardContent className="space-y-3">
            {reductionsView.controls}{reductionsView.sortControls}
            {reductionsView.total === 0 && reductions.length > 0 && <p>Tidak ada hasil.</p>}
            {reductionsView.rows.map((r, n) => <div key={n} className="border-border rounded-xl border p-4"><p className="font-medium">{reductionLabel(r.kind)} · -{r.points} poin</p>
                <p className="text-muted-foreground text-sm">{dateLabel(r.date)} · Oleh: {r.creator}</p>
                <p className="text-muted-foreground text-sm">Dicatat: {r.created}</p>
                {r.case_code && <p className="text-sm">{r.case_code} · {r.case_name}</p>}{r.notes && <p className="text-sm">{r.notes}</p>}
                {r.medical_record_id && <a className="text-primary text-sm underline" href={`/dashboard/medical-records/${r.medical_record_id}`}>Lihat rekam medis</a>}</div>)}
            {!reductions.length && <p className="text-muted-foreground">Belum ada pengurangan poin untuk akun Anda.</p>}
        </CardContent></Card>
        <Card><CardContent><h2 className="font-semibold">Riwayat Surat Peringatan</h2></CardContent><CardContent className="space-y-3">
            {lettersView.controls}{lettersView.sortControls}
            {lettersView.total === 0 && letters.length > 0 && <p>Tidak ada hasil.</p>}
            {lettersView.rows.map(l => <div key={l.code} className="border-border rounded-xl border p-4"><p className="font-medium">{l.title}</p>
                <p className="text-muted-foreground text-sm">{l.code} · {l.kind} · {dateLabel(l.issued)}</p>
                <p className="text-sm">{l.case_code} · {l.case_name}</p><p className="text-muted-foreground text-sm">Dibuat oleh: {l.creator}</p>
                {l.effective && <p className="text-sm">Berlaku {dateLabel(l.effective)}</p>}{l.notes && <p className="whitespace-pre-line text-sm">{l.notes}</p>}
                <Attachments files={l.attachments} kind="letter" /></div>)}
            {!letters.length && <p className="text-muted-foreground">Belum ada surat peringatan untuk akun Anda.</p>}
        </CardContent></Card>
    </main></AppShell></>;
}
