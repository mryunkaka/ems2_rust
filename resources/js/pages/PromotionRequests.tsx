import { useState } from 'react';
import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { ArrowRight, Search } from 'lucide-react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

export type PromotionRequest = {
    id: number; name: string; position: string | null; from_position: string; to_position: string;
    status: string; batch: number | null; joined: string | null; submitted: string;
    reviewed: string | null; reviewed_by_name: string | null; reviewer_note: string | null; notes: string | null; duty_note: string | null; case_title: string | null; case_subject: string | null;
};
export const positionNames: Record<string, string> = {
    trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Assistant',
    general_practitioner: 'General Practitioner', specialist: 'Specialist',
};
type Candidate = { key: string; id: number; patient: string; procedure: string; dpjp: string; role: string; level: string; has_ktp: boolean; has_mri: boolean };
type Eligibility = { from: string | null; to: string | null; batch: number | null; joined: string | null; days: number | null;
    min_days: number | null; notes: string | null; certificates: { label: string; available: boolean }[]; operations: Candidate[];
    minor: number; major: number; dpjp_minor: number; dpjp_major: number; min_minor: number | null; min_major: number | null;
    min_operations: number | null; require_dpjp_minor: boolean; require_dpjp_major: boolean; blocked: string | null; pending: boolean };
type Props = { eligibility?: Eligibility; requests: PromotionRequest[]; review: boolean; status: string; position: string; current_name: string; current_position: string | null };

export default function PromotionRequests({ requests, review, status, position, current_name, current_position, eligibility }: Props) {
    const [search,setSearch] = useState('');
    const columns: Record<string,(r:PromotionRequest)=>string|number|null> = {
        Tanggal:r=>r.submitted, Nama:r=>r.name, Jabatan:r=>r.position, Pengajuan:r=>r.to_position,
        Batch:r=>r.batch, Join:r=>r.joined, Status:r=>r.status, Diproses:r=>r.reviewed, Catatan:r=>r.reviewer_note,
    };
    const view = useTableView(requests.filter(r=>[r.submitted,r.name,r.batch,r.joined,r.status,r.reviewed_by_name,r.reviewer_note,
        positionNames[r.from_position],positionNames[r.to_position]].join(' ').toLowerCase().includes(search.trim().toLowerCase())),columns,10);
    const title = review ? 'Promotion Reviews' : 'Promotion Requests';
    function filter(nextStatus: string, nextPosition: string) {
        router.get('/dashboard/promotion-reviews', { status: nextStatus, ...(nextPosition === 'all' ? {} : { position: nextPosition }) }, { preserveScroll: true });
    }
    return <>
        <Head title={title} />
        <AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header><h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                <p className="text-muted-foreground text-sm">{review ? 'Lihat pengajuan kenaikan jabatan medis.' : 'Data medis dan riwayat pengajuan kenaikan jabatan.'}</p></header>
            {!review && <Card><div className="px-6 pt-5"><h2 className="font-semibold">Data Medis</h2></div>
                <CardContent className="grid gap-4 sm:grid-cols-3">
                    <div><p className="text-muted-foreground text-sm">Nama</p><p className="font-medium">{current_name}</p></div>
                    <div><p className="text-muted-foreground text-sm">Jabatan Saat Ini</p><p className="font-medium">{positionNames[current_position ?? ''] ?? current_position ?? '—'}</p></div>
                </CardContent></Card>}
            {!review && eligibility && <ApplicationForm key={eligibility.from ?? 'none'} eligibility={eligibility} />}
            {review && <Card><CardContent className="space-y-4">
                <div><p className="mb-2 text-sm font-medium">Filter Status</p><div className="flex flex-wrap gap-2">
                    {['pending', 'approved', 'rejected'].map(s => <Button key={s} variant={s === status ? 'default' : 'outline'} onClick={() => filter(s, position)}>{s[0].toUpperCase() + s.slice(1)}</Button>)}
                </div></div>
                <div><p className="mb-2 text-sm font-medium">Filter Posisi</p><div className="flex flex-wrap gap-2">
                    {[['all', 'Semua'], ...Object.entries(positionNames)].map(([key, label]) => <Button key={key} variant={key === position ? 'default' : 'outline'} onClick={() => filter(status, key)}>{label}</Button>)}
                </div></div>
            </CardContent></Card>}
            <Card><div className="px-6 pt-5"><h2 className="font-semibold">{review ? `Daftar Pengajuan (${status.toUpperCase()})` : 'Riwayat Pengajuan'}</h2></div>
                <CardContent className="space-y-3 overflow-x-auto">
                    <Input aria-label="Cari pengajuan jabatan" type="search" placeholder="Cari nama, jabatan, batch, atau catatan" value={search}
                        onChange={ev=>{setSearch(ev.target.value);view.reset();}} />
                    <TablePagination {...view} />
                    <Table className="w-full text-left text-sm"><TableHeader className="bg-muted text-muted-foreground"><TableRow>
                        {['Tanggal', ...(review ? ['Nama', 'Jabatan'] : []), 'Pengajuan', 'Batch', 'Join', 'Status', 'Diproses', 'Catatan', 'Aksi'].map(c => <SortHeading key={c} label={c} column={columns[c]?c:undefined} sort={view.sort} onSort={view.changeSort} />)}
                    </TableRow></TableHeader><TableBody>
                        {view.rows.map(r => <TableRow key={r.id} className="border-b">
                            <TableCell className="whitespace-nowrap p-3">{r.submitted}</TableCell>
                            {review && <><TableCell className="whitespace-nowrap p-3">{r.name}</TableCell><TableCell className="whitespace-nowrap p-3">{positionNames[r.position ?? ''] ?? r.position ?? '—'}</TableCell></>}
                            <TableCell className="whitespace-nowrap p-3">{positionNames[r.from_position] ?? r.from_position} → {positionNames[r.to_position] ?? r.to_position}</TableCell>
                            <TableCell className="p-3">{r.batch ?? '—'}</TableCell><TableCell className="whitespace-nowrap p-3">{r.joined ?? '—'}</TableCell>
                            <TableCell className="p-3">{r.status}</TableCell><TableCell className="whitespace-nowrap p-3">{r.reviewed_by_name ?? '—'}{r.reviewed && <p className="text-muted-foreground text-xs">{r.reviewed}</p>}</TableCell><TableCell className="p-3">{r.reviewer_note ?? '—'}</TableCell>
                            <TableCell className="p-3"><Link className="text-primary inline-flex items-center gap-1" href={`/dashboard/promotion-requests/${r.id}`}>Detail <ArrowRight className="size-4" /></Link></TableCell>
                        </TableRow>)}
                    </TableBody></Table>
                    {view.total === 0 && <p className="text-muted-foreground py-6 text-sm"><Search className="mr-2 inline size-4" />Belum ada pengajuan.</p>}
                </CardContent></Card>
        </main></AppShell>
    </>;
}

function ApplicationForm({ eligibility: e }: { eligibility: Eligibility }) {
    const page = usePage<Props>();
    const debug = new URLSearchParams(page.url.split('?')[1]).get('debug') === '1';
    const form = useForm({ to_position: e.to ?? '', operations: e.operations.map(o => o.key), case_title: '', case_subject: '' });
    const [query,setQuery] = useState('');
    const requiredCount = (e.from==='paramedic' || e.from==='co_asst') && e.min_minor===null && e.min_major===null
        ? Math.max(0,e.min_operations ?? 0) : 0;
    const needed = Math.max(0,requiredCount-form.data.operations.length);
    const incompleteReport=e.from==='co_asst' && (!form.data.case_title.trim() || !form.data.case_subject.trim());
    const visible = e.operations.filter(o=>[o.patient,o.procedure,o.dpjp,o.role==='dpjp'?'DPJP':'Asisten',o.level==='major'?'Mayor':'Minor']
        .join(' ').toLowerCase().includes(query.trim().toLowerCase()));
    const toggle = (key: string, checked: boolean) => form.setData('operations',
        checked ? [...new Set([...form.data.operations, key])] : form.data.operations.filter(k => k !== key));
    return <Card><CardContent className="space-y-4">
        <h2 className="font-semibold">Pengajuan Kenaikan Jabatan</h2>
        {debug && <p className="text-sm text-muted-foreground">Jabatan asli {page.props.current_position ?? '—'} · Normalisasi {e.from ?? '—'} · Tujuan sesuai aturan {e.to ?? '—'} · Pilihan {form.data.to_position || '—'}</p>}
        {e.to && <p>{positionNames[e.from ?? ''] ?? e.from} → {positionNames[e.to] ?? e.to}</p>}
        <div className="text-muted-foreground text-sm">
            Batch {e.batch ?? '—'} · Tanggal masuk {e.joined ?? '—'} · Masa kerja {e.days ?? '—'} hari
            {e.min_days !== null && <> · Minimum {e.min_days} hari</>}
        </div>
        {e.notes && <p className="bg-muted rounded-lg p-3 text-sm">{e.notes}</p>}
        {!!e.certificates.length && <div className="space-y-1 text-sm">{e.certificates.map(c =>
            <p key={c.label}>{c.label} · <span className={c.available ? 'text-emerald-700' : 'text-destructive'}>{c.available ? 'Sudah upload' : 'Belum upload'}</span></p>)}</div>}
        {(e.from === 'paramedic' || e.from === 'co_asst') && <p className="text-sm">
            {e.min_minor !== null && <>Minor {e.require_dpjp_minor ? e.dpjp_minor : e.minor}/{e.min_minor}{e.require_dpjp_minor && ' (DPJP)'}</>}
            {e.min_minor !== null && e.min_major !== null && ' · '}
            {e.min_major !== null && <>Mayor {e.require_dpjp_major ? e.dpjp_major : e.major + e.dpjp_major}/{e.min_major}{e.require_dpjp_major && ' (DPJP)'}</>}
        </p>}
        {(e.from === 'paramedic' || e.from === 'co_asst') && e.min_minor === null && e.min_major === null && e.min_operations !== null &&
            <p className="text-sm">Riwayat tersedia: {e.operations.length} / {e.min_operations} operasi</p>}
        {e.blocked ? <p role="status" className="text-destructive text-sm">{e.blocked}</p> :
            <form className="space-y-4" onSubmit={event => { event.preventDefault(); if(!needed && !incompleteReport && !form.processing) form.post('/dashboard/promotion-requests'); }}>
                {!!e.operations.length && <fieldset className="space-y-2">
                    <legend className="font-medium">Riwayat Operasi</legend>
                    <Input type="search" aria-label="Cari riwayat operasi" placeholder="Cari pasien, tindakan, DPJP, atau peran" value={query} onChange={ev=>setQuery(ev.target.value)} />
                    <div className="flex flex-wrap items-center gap-2 text-sm">
                        <span>{form.data.operations.length} dari {e.operations.length} operasi dipilih</span>
                        <Button type="button" variant="outline" size="sm" onClick={()=>form.setData('operations',e.operations.map(o=>o.key))}>Pilih semua</Button>
                        <Button type="button" variant="outline" size="sm" onClick={()=>form.setData('operations',[])}>Kosongkan pilihan</Button>
                    </div>
                    {query.trim() && visible.length>0 && <div className="flex flex-wrap gap-2">
                        <Button type="button" variant="outline" size="sm" onClick={()=>form.setData('operations',[...new Set([...form.data.operations,...visible.map(o=>o.key)])])}>Pilih hasil pencarian ({visible.length})</Button>
                        <Button type="button" variant="outline" size="sm" onClick={()=>form.setData('operations',form.data.operations.filter(key=>!visible.some(o=>o.key===key)))}>Batalkan pilihan hasil pencarian</Button>
                    </div>}
                    {needed>0 && <p role="status" className="text-destructive text-sm">Pilih {needed} operasi lagi untuk memenuhi minimum {requiredCount} operasi.</p>}
                    {!visible.length && <p className="text-muted-foreground text-sm">Tidak ada operasi yang cocok.</p>}
                    <div className="border-border max-h-80 space-y-2 overflow-y-auto rounded-lg border p-3">
                        {visible.map(o => <label key={o.key} className="flex items-start gap-3 text-sm">
                            <Checkbox  className="mt-1" checked={form.data.operations.includes(o.key)}
                                onCheckedChange={event => toggle(o.key, event)} />
                            <span>{o.patient} · {o.procedure}
                                <span className="block font-medium">{o.level === 'major' ? 'Operasi Mayor' : 'Operasi Minor'}</span>
                                <span className="text-muted-foreground block">DPJP {o.dpjp} · Peran Anda {o.role==='dpjp'?'DPJP':'Asisten'}</span>
                                <span className="text-muted-foreground block">Dokumen · KTP {o.has_ktp ? '✓' : '✗'} · MRI {o.has_mri ? '✓' : '✗'}</span>
                            </span>
                        </label>)}
                    </div>
                </fieldset>}
                {e.from === 'co_asst' && <>
                    <label className="grid gap-1 text-sm">Judul Laporan Kasus<Input required maxLength={255} value={form.data.case_title} onChange={ev => form.setData('case_title', ev.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Isi Laporan Kasus<Textarea required maxLength={5000} value={form.data.case_subject} onChange={ev => form.setData('case_subject', ev.target.value)} /></label>
                </>}
                {Object.values(form.errors).map((error, i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
                <Button type="submit" disabled={form.processing || needed>0 || incompleteReport}>Kirim Pengajuan</Button>
            </form>}
    </CardContent></Card>;
}
