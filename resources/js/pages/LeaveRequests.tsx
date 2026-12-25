import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Request = { id: number; kind: 'leave' | 'resign'; code: string | null; name: string; position: string | null;
    batch: number | null; role: string | null;
    start: string | null; end: string | null; days: number | null; reason_ic: string | null; reason_ooc: string | null;
    status: string; created: string; reviewer: string | null; reviewed: string | null; reply: string | null };
type Props = { requests: Request[]; pending: Request[]; can_review: boolean; today: string; tab: 'cuti' | 'resign' | 'approval' };

export default function LeaveRequests({ requests, pending, can_review, today, tab }: Props) {
    const [selected, setSelected] = useState<Request | null>(null);
    const [decision, setDecision] = useState<'approved' | 'rejected' | null>(null);
    const leave = useForm({ start_date: '', end_date: '', reason_ic: '', reason_ooc: '' });
    const days = Math.floor((Date.parse(leave.data.end_date) - Date.parse(leave.data.start_date)) / 86400000) + 1;
    const resign = useForm({ reason_ic: '', reason_ooc: '' });
    const review = useForm({ status: 'approved', reason: '' });
    const { status } = usePage<{ status?: string }>().props;
    function submit(e: FormEvent) {
        e.preventDefault();
        if (tab === 'cuti') leave.post('/dashboard/leave-requests/leave', { preserveScroll: true, onSuccess: () => leave.reset() });
        else resign.post('/dashboard/leave-requests/resign', { preserveScroll: true, onSuccess: () => resign.reset() });
    }
    function decide(e: FormEvent) {
        e.preventDefault();
        if (!selected || !decision) return;
        review.transform(data => ({ ...data, status: decision }));
        review.post(`/dashboard/leave-requests/${selected.kind}/${selected.id}/decision`, {
            preserveScroll: true, onSuccess: () => { setSelected(null); setDecision(null); review.reset(); },
        });
    }
    function open(item: Request) {
        setSelected(item);
        setDecision(null);
        review.reset();
        review.clearErrors();
    }
    const form = tab === 'cuti' ? leave : resign;
    return <><Head title="Leave & Resign Requests" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header><h1 className="text-2xl font-semibold tracking-tight">Leave & Resign Requests</h1>
                <p className="text-muted-foreground text-sm">Ajukan cuti atau resign dan pantau hasil pengajuan Anda.</p></header>
            {status && <p role="status" className={status === 'Anda tidak dapat mengakses halaman ini karena sedang cuti.'
                ? 'rounded-xl border border-amber-200 bg-amber-50 p-3 text-amber-900'
                : 'rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-emerald-800'}>{status}</p>}
            <Card><CardContent className="space-y-4">
                <nav aria-label="Tab pengajuan" className="flex flex-wrap gap-2">{(['cuti','resign', ...(can_review ? ['approval' as const] : [])] as const).map(t =>
                    <Button key={t} variant={tab === t ? 'default' : 'outline'} render={<Link href={'/dashboard/leave-requests?tab=' + t} />} aria-current={tab === t ? 'page' : undefined}>
                        {t === 'cuti' ? 'Pengajuan Cuti' : t === 'resign' ? 'Pengajuan Resign' : 'Approval'}
                    </Button>)}</nav>
                {tab !== 'approval' && <><h2 className="font-semibold">{tab === 'cuti' ? 'Form Pengajuan Cuti' : 'Form Pengajuan Resign'}</h2>
                <form onSubmit={submit} className="grid gap-4 sm:grid-cols-2">
                    {tab === 'cuti' && <>
                        <label className="grid gap-1.5 text-sm font-medium">Tanggal Mulai Cuti<Input type="date" min={today} required value={leave.data.start_date} onChange={e => leave.setData('start_date', e.target.value)} /></label>
                        <label className="grid gap-1.5 text-sm font-medium">Tanggal Selesai Cuti<Input type="date" min={leave.data.start_date || today} required value={leave.data.end_date} onChange={e => leave.setData('end_date', e.target.value)} /></label>
                    </>}
                    {(['reason_ic','reason_ooc'] as const).map((key,i) => <label key={key} className="grid gap-1.5 text-sm font-medium">{i ? 'Alasan OOC (Out of Character)' : 'Alasan IC (In Character)'}
                        <Textarea required maxLength={4000} value={form.data[key]} onChange={e => { if (tab === 'cuti') leave.setData(key, e.target.value); else resign.setData(key, e.target.value); }} />
                        {form.errors[key] && <span className="text-destructive">{form.errors[key]}</span>}</label>)}
                    {'start_date' in leave.errors && <p className="text-destructive text-sm">{leave.errors.start_date}</p>}
                    {tab === 'cuti' && leave.errors.end_date && <p className="text-destructive text-sm">{leave.errors.end_date}</p>}
                    {tab === 'cuti' && <p className="text-muted-foreground text-sm sm:col-span-2">{days > 0 ? 'Durasi cuti '+days+' hari, termasuk tanggal mulai dan selesai.' : 'Pilih tanggal mulai dan selesai untuk melihat durasi.'} Anda tetap dapat login selama cuti.</p>}
                    <div className="sm:col-span-2"><Button disabled={form.processing} type="submit">{tab === 'cuti' ? 'Ajukan Cuti' : 'Ajukan Resign'}</Button></div>
                </form></>}
            </CardContent></Card>
            {tab !== 'approval' && <Card><CardContent className="space-y-4"><h2 className="font-semibold">Riwayat Pengajuan</h2>
                <RequestTable key={tab} items={requests.filter(r => r.kind === (tab === 'cuti' ? 'leave' : 'resign'))}
                    manager={false} kind={tab === 'cuti' ? 'leave' : 'resign'} open={open} /></CardContent></Card>}
            {can_review && tab === 'approval' && (['leave','resign'] as const).map(kind => <Card key={kind}><CardContent className="space-y-4">
                <h2 className="font-semibold">Approval {kind === 'leave' ? 'Cuti' : 'Resign'}</h2>
                <RequestTable items={pending.filter(r => r.kind === kind)} manager kind={kind} open={open} /></CardContent></Card>)}
            <Dialog open={!!selected} onOpenChange={open => { if (!open) { setSelected(null); setDecision(null); } }}>
                <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-xl"><DialogHeader><DialogTitle>Detail Pengajuan</DialogTitle><DialogDescription>{selected?.code}</DialogDescription></DialogHeader>
                    {selected && <><div className="grid gap-3 text-sm">{[
                        ['Nama',selected.name],['Jabatan',selected.position],['Role',selected.role],['Batch',selected.batch?.toString()],
                        ['Diajukan',selected.created],['Jenis',selected.kind==='leave'?'Cuti':'Resign'],['Durasi',selected.days ? selected.days+' hari' : null],['Periode',selected.start ? `${selected.start} – ${selected.end}` : '—'],
                        ['Status',selected.status],['Alasan IC',selected.reason_ic],['Alasan OOC',selected.reason_ooc],
                        ['Reviewer',selected.reviewer],['Diproses',selected.reviewed],[selected.status==='rejected'?'Alasan penolakan':'Balasan',selected.reply],
                    ].map(([k,v]) => <div key={k}><p className="text-muted-foreground">{k}</p><p className="whitespace-pre-wrap">{v ?? '—'}</p></div>)}</div>
                    {can_review && pending.some(r => r.id === selected.id && r.kind === selected.kind) && <>
                        {!decision && <div className="flex gap-2"><Button onClick={() => setDecision('approved')}>Setujui</Button><Button variant="destructive" onClick={() => setDecision('rejected')}>Tolak</Button></div>}
                        {decision && <form onSubmit={decide} className="space-y-3">
                            {decision === 'approved' && selected.kind === 'resign' ?
                                <p role="alert" className="text-destructive text-sm">Persetujuan resign akan menonaktifkan akun {selected.name}, mengakhiri sesinya, dan menghentikan akses login.</p>
                                : <label className="grid gap-1.5 text-sm font-medium">{decision === 'rejected' ? 'Alasan Penolakan' : 'Balasan Manajemen'}
                            <Textarea required maxLength={2000} minLength={decision === 'approved' && selected.kind === 'leave' ? 20 : undefined} value={review.data.reason} onChange={e => review.setData('reason', e.target.value)} />
                            <span className="text-muted-foreground text-xs">{decision==='approved' && 'Minimal 20 karakter · '}{review.data.reason.trim().length}/2000</span></label>}
                            {review.errors.reason && <p className="text-destructive text-sm">{review.errors.reason}</p>}
                            <div className="flex flex-wrap gap-2">
                                <Button type="button" variant="outline" disabled={review.processing} onClick={()=>{setDecision(null);review.reset();review.clearErrors();}}>Batal</Button>
                                <Button variant={decision==='rejected'||selected.kind==='resign'?'destructive':'default'} disabled={review.processing} type="submit">
                                    {decision==='rejected'?'Konfirmasi penolakan':selected.kind==='resign'?'Setujui dan nonaktifkan akun':'Setujui cuti'}
                                </Button>
                            </div></form>}
                    </>}</>}
                </DialogContent>
            </Dialog>
        </main></AppShell></>;
}

function RequestTable({items,manager,kind,open}: {
    items: Request[]; manager: boolean; kind: Request['kind']; open: (item: Request) => void;
}) {
        const [search, setSearch] = useState('');
        const filtered = items.filter(r => [r.code, r.name, r.status, r.role, r.position, r.start, r.end, r.created, r.reason_ic, r.reason_ooc, r.reply, r.reviewer].some(v => v?.toLowerCase().includes(search.toLowerCase().trim())));
        const columns = manager
            ? ['Nama Medis', 'Kode', ...(kind === 'leave' ? ['Periode', 'Durasi', 'Alasan IC', 'Alasan OOC'] : ['Role', 'Alasan IC']), 'Aksi']
            : ['Kode', ...(kind === 'leave' ? ['Tanggal', 'Durasi'] : []), 'Status', 'Alasan Ditolak', 'Aksi'];
        const sorters: Record<string,(r:Request)=>string|number|null> = {
            'Nama Medis':r=>r.name, Kode:r=>r.code, Periode:r=>r.start, Durasi:r=>r.days,
            Tanggal:r=>r.start, Role:r=>r.role, Status:r=>r.status, 'Alasan Ditolak':r=>r.reply,
        };
        const view = useTableView(filtered,sorters,10);
        return <div className="min-w-0 space-y-3">
            <Input type="search" aria-label={'Cari pengajuan '+kind} placeholder="Cari nama, kode, alasan, atau status" value={search}
                onChange={e=>{setSearch(e.target.value);view.reset();}} />
            <TablePagination {...view} />
            <Table className="w-full text-left text-sm">
            <TableHeader className="bg-muted"><TableRow>{columns.map(c => <SortHeading key={c} label={c} column={sorters[c]?c:undefined} sort={view.sort} onSort={view.changeSort} />)}</TableRow></TableHeader>
            <TableBody>{view.rows.map(r => <TableRow key={r.kind + r.id} className="border-b">
                {manager && <TableCell className="whitespace-nowrap p-3"><strong>{r.name}</strong><p className="text-muted-foreground text-xs">{r.position ?? '—'} | Batch {r.batch ?? '—'}</p></TableCell>}
                <TableCell className="whitespace-nowrap p-3"><strong>{r.code ?? '—'}</strong><p className="text-muted-foreground text-xs">{r.created}</p></TableCell>
                {kind === 'leave' && <><TableCell className="whitespace-nowrap p-3">{r.start} – {r.end}</TableCell><TableCell className="whitespace-nowrap p-3">{r.days} hari</TableCell></>}
                {manager ? <>{kind === 'resign' && <TableCell className="p-3">{r.role ?? '—'}</TableCell>}
                    <TableCell className="max-w-xs truncate p-3" title={r.reason_ic ?? ''}>{r.reason_ic ?? '—'}</TableCell>
                    {kind === 'leave' && <TableCell className="max-w-xs truncate p-3" title={r.reason_ooc ?? ''}>{r.reason_ooc ?? '—'}</TableCell>}</>
                    : <><TableCell className="p-3">{r.status}{r.status === 'approved' && r.reviewer && <p className="text-muted-foreground text-xs">Oleh {r.reviewer}</p>}</TableCell>
                    <TableCell className="max-w-xs truncate p-3" title={r.reply ?? ''}>{r.status === 'rejected' ? r.reply ?? '—' : '—'}</TableCell></>}
                <TableCell className="p-3"><Button variant="outline" onClick={() => open(r)}>Detail</Button></TableCell>
            </TableRow>)}</TableBody></Table>{!filtered.length && <p className="text-muted-foreground p-4">Belum ada pengajuan.</p>}</div>;
    }
