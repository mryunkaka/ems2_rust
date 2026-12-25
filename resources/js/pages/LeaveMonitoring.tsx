import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type Medic = { id: number; name: string; division: string | null; position: string | null; batch: number | null;
    status: string; on_leave: boolean; start: string | null; end: string | null; latest_request_id: number | null;
    latest_resign_id: number | null; latest_resign_status: string | null; latest_resign_code: string | null;
    latest_code: string | null; latest_status: string | null; latest_start: string | null; latest_end: string | null;
    latest_days: number | null; latest_created: string | null; reason_ic: string | null; reason_ooc: string | null;
    rejection_reason: string | null; approved_count: number; resigned_at: string | null; resigned_by: string | null;
    resign_reason: string | null; returned_at: string | null; returned_by: string | null; approved_by: string | null };

function leaveProgress(start: string | null, end: string | null, today: string) {
    if (!start || !end) return null;
    const day = (value: string) => Date.parse(value + 'T00:00:00Z') / 86400000;
    const total = day(end) - day(start) + 1;
    if (!Number.isFinite(total) || total < 1) return null;
    const used = Math.max(0, Math.min(total, day(today) - day(start) + 1));
    return { used, total, remaining: total - used, percent: Math.round(used / total * 100) };
}
const statusValues: Record<string, string> = { Semua: 'all', Active: 'active', Pending: 'pending', 'On Leave': 'on_cuti', Scheduled: 'scheduled', Resigned: 'resigned' };

export default function LeaveMonitoring({ medics, today, batches, filters }: {
    medics: Medic[]; today: string; batches: number[]; filters: { status: string; batch: number | null };
}) {
    const status = Object.keys(statusValues).find(label => statusValues[label] === filters.status) ?? 'Semua';
    const batch = filters.batch == null ? 'Semua' : String(filters.batch);
    const changeFilters = (nextStatus: string, nextBatch: string) => {
        router.get('/dashboard/leave-monitoring', {
            status: statusValues[nextStatus],
            batch: nextBatch === 'Semua' ? undefined : Number(nextBatch),
        }, { preserveState: true, preserveScroll: true, replace: true });
    };
    const [search, setSearch] = useState('');
    const [selected, setSelected] = useState<Medic | null>(null);
    const [detail, setDetail] = useState<Medic | null>(null);
    const [decision, setDecision] = useState<'approved' | 'rejected' | null>(null);
    const [resignEdit, setResignEdit] = useState<Medic | null>(null);
    const correction = useForm({ status: 'pending', reason: '' });
    const form = useForm({ notes: '' });
    const review = useForm({ status: 'approved', reason: '' });
    const { status: flash } = usePage<{ status?: string }>().props;
    const rows = medics.filter(m => (status === 'Semua' || (status === 'On Leave' ? m.on_leave : m.status === status || (status === 'Active' && m.status === 'Scheduled'))) &&
        (batch === 'Semua' || String(m.batch) === batch) && m.name.toLowerCase().includes(search.trim().toLowerCase()));
    const priority: Record<string, number> = { Pending: 0, Scheduled: 1, 'On Leave': 2, Resigned: 3, Active: 4 };
    const columns: Record<string, (m: Medic) => string | number | null> = {
        name: m => m.name, division: m => m.division, position: m => m.position, batch: m => m.batch,
        status: m => priority[m.status] ?? 5, progress: m => m.start, reason: m => m.resign_reason ?? m.reason_ic,
        returned: m => m.returned_at,
    };
    const headings: [string, string?][] = [['Nama','name'], ['Divisi','division'], ['Posisi','position'],
        ['Batch','batch'], ['Status','status'], ['Informasi Cuti','progress'], ['Alasan','reason'],
        ['Kembali Kerja','returned'], ['Aksi']];
    const view = useTableView(rows, columns, 10);
    return <><Head title="Leave & Resign Monitoring" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Leave & Resign Monitoring</h1><p className="text-muted-foreground text-sm">Monitoring status cuti dan resign tenaga medis · {today}</p></header>
        {flash && <p role="status" className="text-emerald-700">{flash}</p>}
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{[['Total User',medics.length],
            ['Active',medics.filter(m => ['Active','Pending','Scheduled'].includes(m.status)).length],
            ['On Leave',medics.filter(m => m.status === 'On Leave').length],
            ['Resigned',medics.filter(m => m.status === 'Resigned').length]].map(([label,value]) =>
            <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}</div>
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Filter Monitoring</h2>
            <div className="flex flex-wrap gap-2">{['Semua','Active','Pending','On Leave','Scheduled','Resigned'].map(s => <Button key={s} variant={s === status ? 'default' : 'outline'} onClick={() => changeFilters(s, batch)}>{s}</Button>)}</div>
            <div className="flex flex-wrap gap-2">{['Semua',...batches.map(String)].map(b => <Button key={b} variant={b === batch ? 'default' : 'outline'} onClick={() => changeFilters(status, b)}>{b === 'Semua' ? 'Semua Batch' : 'Batch ' + b}</Button>)}</div>
            <Input placeholder="Cari nama medis" value={search} onChange={e => { setSearch(e.target.value); view.reset(); }} />
            <TablePagination {...view} />
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                {headings.map(([label, column]) => <SortHeading key={label} label={label} column={column} sort={view.sort} onSort={view.changeSort} />)}
            </TableRow></TableHeader><TableBody>{view.rows.map(m => {
                const progress = m.status === 'On Leave' ? leaveProgress(m.start, m.end, today) : null;
                return <TableRow key={m.id} className="border-b">{[m.name,m.division,m.position,m.batch,m.status].map((v,i) => <TableCell key={i} className="whitespace-nowrap p-3">{v ?? '—'}</TableCell>)}
                    <TableCell className="min-w-44 p-3">{m.status === 'Pending' ? <>Menunggu approval<p className="text-muted-foreground">{m.latest_start} – {m.latest_end} · {m.latest_days} hari</p></> :
                        progress ? <><p>{progress.used}/{progress.total} hari · {progress.percent}%</p><progress className="w-full accent-amber-500" value={progress.used} max={progress.total} /><p>Sisa {progress.remaining} hari</p></> :
                        m.status === 'Scheduled' ? <>{m.start} – {m.end}<p className="text-muted-foreground">Menunggu mulai cuti</p></> : `${m.approved_count} riwayat cuti`}</TableCell>
                    <TableCell className="max-w-64 whitespace-pre-wrap p-3">{m.status === 'Resigned' ? m.resign_reason ?? '—' :
                        ['Pending','On Leave','Scheduled'].includes(m.status) ? [m.reason_ic && 'IC: ' + m.reason_ic, m.reason_ooc && 'OOC: ' + m.reason_ooc].filter(Boolean).join('\n') || '—' : m.rejection_reason ?? '—'}</TableCell>
                    <TableCell className="whitespace-nowrap p-3">{m.returned_at ?? '—'}{m.returned_by && <p>{m.returned_by}</p>}</TableCell>
                    <TableCell className="space-y-2 p-3"><Button variant="outline" onClick={() => { setDetail(m); setDecision(null); review.reset(); review.clearErrors(); }}>Detail</Button>
                        {m.status === 'On Leave' && <Button variant="outline" onClick={() => { form.reset(); setSelected(m); }}>Kembali Kerja</Button>}</TableCell></TableRow>;
            })}</TableBody></Table>
            {!rows.length && <p className="text-muted-foreground p-4">Tidak ada data.</p>}</div>
        </CardContent></Card>
        <Dialog open={!!selected} onOpenChange={open => { if (!open) setSelected(null); }}>
            <DialogContent><DialogHeader><DialogTitle>Konfirmasi Kembali Kerja</DialogTitle><DialogDescription>{selected?.name}</DialogDescription></DialogHeader>
                <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (selected) form.post(`/dashboard/leave-monitoring/${selected.id}/return`, { onSuccess: () => setSelected(null) }); }}>
                    <label className="grid gap-2 text-sm">Catatan <Textarea value={form.data.notes} onChange={e => form.setData('notes', e.target.value)} /></label>
                    <Button type="submit" disabled={form.processing}>Konfirmasi</Button>
                </form>
            </DialogContent>
        </Dialog>
        <Dialog open={!!resignEdit} onOpenChange={open => { if (!open) setResignEdit(null); }}>
            <DialogContent><DialogHeader><DialogTitle>Ubah Status Resign</DialogTitle><DialogDescription>{resignEdit?.name} · {resignEdit?.latest_resign_code}</DialogDescription></DialogHeader>
                <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (resignEdit?.latest_resign_id)
                    correction.post('/dashboard/resign-history/' + resignEdit.latest_resign_id + '/status', { onSuccess: () => setResignEdit(null) }); }}>
                    <label className="grid gap-2 text-sm">Status Baru<FormSelect className={nativeSelectClass()} value={correction.data.status} onValueChange={selectedValue => correction.setData('status', selectedValue)}>
                        {['pending','approved','rejected'].map(s => <option key={s}>{s}</option>)}</FormSelect></label>
                    <label className="grid gap-2 text-sm">Alasan Perubahan<Textarea required maxLength={2000} value={correction.data.reason} onChange={e => correction.setData('reason', e.target.value)} /></label>
                    {correction.errors.reason && <p className="text-destructive text-sm">{correction.errors.reason}</p>}
                    <Button type="submit" disabled={correction.processing}>Simpan Perubahan</Button>
                </form>
            </DialogContent>
        </Dialog>
        <Dialog open={!!detail} onOpenChange={open => { if (!open) setDetail(null); }}>
            <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-xl"><DialogHeader><DialogTitle>Detail Monitoring</DialogTitle><DialogDescription>{detail?.name}</DialogDescription></DialogHeader>
                {detail && <><div className="grid gap-2 text-sm">{[
                    ['Status', detail.status], ['Kode pengajuan', detail.latest_code], ['Diajukan', detail.latest_created],
                    ['Periode pengajuan', detail.latest_start && detail.latest_end ? detail.latest_start + ' – ' + detail.latest_end : null],
                    ['Alasan IC', detail.reason_ic], ['Alasan OOC', detail.reason_ooc], ['Alasan penolakan', detail.rejection_reason],
                    ['Penyetuju cuti', detail.approved_by], ['Resign', detail.resigned_at], ['Disetujui oleh', detail.resigned_by],
                    ['Alasan resign', detail.resign_reason], ['Pengajuan resign', detail.latest_resign_code],
                    ['Status pengajuan resign', detail.latest_resign_status],
                ].map(([label,value]) => <div key={label}><p className="text-muted-foreground">{label}</p><p className="whitespace-pre-wrap">{value ?? '—'}</p></div>)}</div>
                {detail.latest_resign_id && <Button variant="outline" onClick={() => {
                    correction.setData({ status: detail.latest_resign_status ?? 'pending', reason: '' });
                    correction.clearErrors(); setResignEdit(detail); setDetail(null);
                }}>Ubah Status Resign</Button>}
                {detail.latest_status === 'pending' && detail.status !== 'Resigned' && detail.latest_request_id && <>
                    {!decision ? <div className="flex gap-2"><Button onClick={() => setDecision('approved')}>Setujui</Button><Button variant="destructive" onClick={() => setDecision('rejected')}>Tolak</Button></div> :
                        <form className="space-y-3" onSubmit={e => { e.preventDefault(); review.transform(data => ({ ...data, status: decision }));
                            review.post(`/dashboard/leave-requests/leave/${detail.latest_request_id}/decision`, { onSuccess: () => setDetail(null) }); }}>
                            <label className="grid gap-1 text-sm">{decision === 'approved' ? 'Balasan persetujuan' : 'Alasan penolakan'}
                                <Textarea required minLength={decision === 'approved' ? 20 : 1} value={review.data.reason} onChange={e => review.setData('reason', e.target.value)} /></label>
                            {review.errors.reason && <p className="text-destructive">{review.errors.reason}</p>}
                            <Button disabled={review.processing} type="submit">Konfirmasi</Button>
                        </form>}
                </>}</>}
            </DialogContent>
        </Dialog>
    </main></AppShell></>;
}
