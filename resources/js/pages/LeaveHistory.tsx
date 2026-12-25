import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type History = { id: number; user_id: number; active: boolean; name: string; division: string | null; position: string | null; code: string | null;
    start: string; end: string; days: number; status: string; created: string; approver: string | null;
    returned: string | null; confirmed_by: string | null; early: boolean; used_days: number | null; reason: string | null; changed_at: string | null };
export default function LeaveHistory({ history, can_edit }: { history: History[]; can_edit: boolean }) {
    const [search, setSearch] = useState('');
    const [selected, setSelected] = useState<History | null>(null);
    const form = useForm({ status: 'pending', reason: '' });
    const { status: flash } = usePage<{ status?: string }>().props;
    const rows = history.filter(r => [r.name,r.code,r.status].some(v => v?.toLowerCase().includes(search.trim().toLowerCase())));
    const columns: Record<string, (r: History) => string | number | null> = {
        created: r => r.created, name: r => r.name, division: r => r.division, code: r => r.code,
        start: r => r.start, days: r => r.days, status: r => r.status, approver: r => r.approver,
        returned: r => r.returned, confirmed_by: r => r.confirmed_by, reason: r => r.reason,
    };
    const view = useTableView(rows, columns, 25);
    const headings: [string, string?][] = [
        ['Tanggal Pengajuan','created'], ['Nama Medis','name'], ['Divisi / Posisi','division'], ['Kode','code'],
        ['Periode Pengajuan','start'], ['Total Hari','days'], ['Status','status'], ['Approver','approver'],
        ['Tanggal Kembali Kerja','returned'], ['Dikonfirmasi Oleh','confirmed_by'], ['Alasan Status','reason'],
        ...(can_edit ? [['Aksi'] as [string]] : []),
    ];
    const stats = [['Total Pengaju Cuti',new Set(history.map(r => r.user_id)).size],['Total Pengajuan Cuti',history.length],
        ['Cuti Approved',history.filter(r => r.status === 'approved').length],['Kembali Lebih Awal',history.filter(r => r.early).length]];
    return <><Head title="Leave History" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Leave History</h1><p className="text-muted-foreground text-sm">Riwayat cuti dan informasi kembali bekerja.</p></header>
        {flash && <p role="status" className="text-emerald-700">{flash}</p>}
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{stats.map(([label,value]) => <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}</div>
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">History Pengajuan Cuti</h2>
            <Input placeholder="Cari nama, kode, atau status" value={search} onChange={e => { setSearch(e.target.value); view.reset(); }} />
            <TablePagination {...view} />
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                {headings.map(([label, column]) => <SortHeading key={label} label={label} column={column} sort={view.sort} onSort={view.changeSort} />)}
            </TableRow></TableHeader><TableBody>{view.rows.map(r => <TableRow key={r.id} className="border-b">
                <TableCell className="whitespace-nowrap p-3">{r.created}</TableCell>
                <TableCell className="whitespace-nowrap p-3"><strong>{r.name}</strong><p className="text-muted-foreground text-xs">{r.active ? 'Aktif' : 'Nonaktif'}</p></TableCell>
                <TableCell className="whitespace-nowrap p-3">{r.division ?? '—'}<p className="text-muted-foreground text-xs">{r.position ?? '—'}</p></TableCell>
                <TableCell className="whitespace-nowrap p-3">{r.code ?? '—'}</TableCell>
                <TableCell className="whitespace-nowrap p-3">{r.start} – {r.end}</TableCell>
                <TableCell className="whitespace-nowrap p-3">{r.days} hari{r.early && r.used_days != null && <p className="text-muted-foreground text-xs">Dipakai: {r.used_days} hari</p>}</TableCell>
                {[r.status,r.approver,r.returned,r.confirmed_by].map((v,i) => <TableCell key={i} className="whitespace-nowrap p-3">{v ?? '—'}</TableCell>)}
                <TableCell className="whitespace-nowrap p-3">{r.reason ?? '—'}{r.changed_at && <p className="text-muted-foreground text-xs">Diubah {r.changed_at}</p>}</TableCell>
                {can_edit && <TableCell className="p-3"><Button variant="outline" onClick={() => { form.setData({ status: r.status, reason: '' }); form.clearErrors(); setSelected(r); }}>Ubah Status</Button></TableCell>}
            </TableRow>)}</TableBody></Table>
            {!rows.length && <p className="text-muted-foreground p-4">Belum ada riwayat.</p>}</div>
        </CardContent></Card>
        <Dialog open={!!selected} onOpenChange={open => { if (!open) setSelected(null); }}>
            <DialogContent><DialogHeader><DialogTitle>Ubah Status Cuti</DialogTitle><DialogDescription>{selected?.name}</DialogDescription></DialogHeader>
                <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (selected) form.post(`/dashboard/leave-history/${selected.id}/status`, { onSuccess: () => setSelected(null) }); }}>
                    <label className="grid gap-2 text-sm">Status Baru<FormSelect className={nativeSelectClass()} value={form.data.status} onValueChange={selectedValue => form.setData('status',selectedValue)}>
                        {['pending','approved','rejected'].map(s => <option key={s}>{s}</option>)}</FormSelect></label>
                    <label className="grid gap-2 text-sm">Alasan Perubahan<Textarea required value={form.data.reason} onChange={e => form.setData('reason',e.target.value)} /></label>
                    {form.errors.reason && <p className="text-destructive">{form.errors.reason}</p>}
                    <Button type="submit" disabled={form.processing}>Simpan Perubahan</Button>
                </form>
            </DialogContent>
        </Dialog>
    </main></AppShell></>;
}
