import { HospitalName } from '@/components/hospital';
import { useSearchableTable } from '@/components/table-pagination';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { IdentityPhotoField } from '@/components/identity-photo-field';
import { Checkbox } from '@/components/ui/checkbox';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { Download, FileImage, Pencil, Plus, Settings, Utensils } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Restaurant = { id: number; name: string; price: string; tax: string };
type Consumption = {
    id: number; code: string; restaurant_id: number; restaurant: string; recipient: string; recipient_id: number;
    date: string; time: string; packets: number; price: string; subtotal: string; tax: string; total: string;
    notes: string | null; status: string; has_local_file: boolean; has_legacy_file: boolean; can_edit: boolean;
    paid_by_name: string | null; paid_at: string | null; tax_percentage: string;
};
type Props = {
    consumptions: Consumption[]; restaurants: Restaurant[]; range: string; from: string | null; to: string | null;
    totals: { packets: number; subtotal: string; tax: string; total: string };
    can_manage: boolean; can_delete: boolean; recipient: string;
};
const ranges = [['today', 'Hari ini'], ['yesterday', 'Kemarin'], ['last7', '7 hari terakhir'], ['week1', 'Minggu 1'], ['week2', 'Minggu 2'], ['week3', 'Minggu 3'], ['week4', 'Minggu berjalan'], ['month1', 'Bulan berjalan'], ['custom', 'Custom']];
const labels: Record<string, string> = { pending: 'Pending', approved: 'Approved', paid: 'Paid', cancelled: 'Cancelled' };
function localDateTime() {
    const parts = new Intl.DateTimeFormat('sv-SE', { timeZone: 'Asia/Jakarta', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date());
    const [date, time] = parts.split(' ');
    return { date, time };
}
function money(value: string | number) {
    return '$' + Number(value).toLocaleString('en-US', { maximumFractionDigits: 2 });
}
function paymentDate(value: string) {
    const date = new Date(value + '+07:00');
    return new Intl.DateTimeFormat('id-ID', {
        timeZone: 'Asia/Jakarta', weekday: 'long', day: '2-digit', month: 'short', year: 'numeric',
        hour: '2-digit', minute: '2-digit', hourCycle: 'h23',
    }).format(date);
}

export default function RestaurantConsumptions({ consumptions, totals, restaurants, range, from, to, can_manage, can_delete, recipient }: Props) {
    const view = useSearchableTable(consumptions, {
        Kode:r=>r.code, 'Tanggal & Jam':r=>r.date+' '+r.time, Restoran:r=>r.restaurant, Penerima:r=>r.recipient,
        Paket:r=>r.packets, 'Harga/Paket':r=>Number(r.price), Subtotal:r=>Number(r.subtotal), Pajak:r=>Number(r.tax),
        Total:r=>Number(r.total), Status:r=>labels[r.status] ?? r.status,
    }, 'Cari konsumsi, kode, penerima, atau restoran', r=>[r.paid_by_name,r.notes], {key:'Restoran',descending:false});
    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<number | null>(null);
    const [action, setAction] = useState<{ id?: number; action: string; bulk?: boolean } | null>(null);
    const [selected, setSelected] = useState<number[]>([]);
    const [selectedRange, setSelectedRange] = useState(range);
    const [start, setStart] = useState(from ?? '');
    const [end, setEnd] = useState(to ?? '');
    const now = localDateTime();
    const empty = { restaurant_id: restaurants[0]?.id ?? 0, delivery_date: now.date, delivery_time: now.time, packet_count: 1, notes: '', ktp_file: null as File | null };
    const form = useForm(empty);
    const { status } = usePage<{ status?: string }>().props;
    const restaurant = restaurants.find((r) => r.id === form.data.restaurant_id);
    const subtotal = Number(restaurant?.price ?? 0) * form.data.packet_count;
    const tax = Math.round(subtotal * Number(restaurant?.tax ?? 0)) / 100;

    function edit(item?: Consumption) {
        setEditing(item?.id ?? null);
        form.clearErrors();
        form.setData(item ? {
            restaurant_id: item.restaurant_id, delivery_date: item.date, delivery_time: item.time,
            packet_count: item.packets, notes: item.notes ?? '', ktp_file: null,
        } : { ...empty, delivery_date: localDateTime().date, delivery_time: localDateTime().time });
        setOpen(true);
    }
    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!restaurant || form.processing) return;
        if (form.data.ktp_file && form.data.ktp_file.size > 8*1024*1024) {
            form.setError('ktp_file','Ukuran foto KTP maksimal 8 MB.');
            return;
        }
        form.post(editing === null ? '/dashboard/restaurant-consumptions' : `/dashboard/restaurant-consumptions/${editing}/update`, {
            forceFormData: true, preserveScroll: true, onSuccess: () => setOpen(false),
        });
    }
    function filter(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        router.get('/dashboard/restaurant-consumptions', { range: selectedRange, from: selectedRange === 'custom' ? start : undefined, to: selectedRange === 'custom' ? end : undefined });
    }
    function confirmAction() {
        if (!action) return;
        const url = action.bulk ? '/dashboard/restaurant-consumptions/bulk' : `/dashboard/restaurant-consumptions/${action.id}/action`;
        router.post(url, action.bulk ? { action: action.action, ids: selected } : { action: action.action }, {
            preserveScroll: true, onSuccess: () => { setAction(null); setSelected([]); },
        });
    }
    function toggle(id: number) {
        setSelected((current) => current.includes(id) ? current.filter((value) => value !== id) : [...current, id]);
    }
    const allSelected = view.filtered.length > 0 && view.filtered.every((item) => selected.includes(item.id));
    function toggleAll() {
        setSelected(allSelected ? [] : view.filtered.map((item) => item.id));
    }
    const exportParams = new URLSearchParams({ range });
    if (range === 'custom' && from && to) { exportParams.set('from', from); exportParams.set('to', to); }
    return <>
        <Head title="Restaurant Consumption" />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="flex flex-wrap items-end justify-between gap-3">
                    <div className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm"><Utensils className="size-4" /> <HospitalName /> Hospital</p>
                        <h1 className="text-2xl font-semibold tracking-tight">Restaurant Consumption</h1>
                        <p className="text-muted-foreground text-sm">Catat dan kelola konsumsi restoran beserta pembayaran.</p>
                    </div>
                    <div className="flex flex-wrap gap-2">
                        <a className="border-input inline-flex items-center gap-2 rounded-4xl border px-3 py-2 text-sm" href={`/dashboard/restaurant-consumptions/export?${exportParams}`}><Download className="size-4" /> Export</a>
                        {can_manage && <Link className={buttonVariants({ variant: 'outline' })} href="/dashboard/restaurant-settings"><Settings className="size-4" /> Restaurant Settings</Link>}
                        <Button onClick={() => edit()} disabled={!restaurants.length}><Plus className="size-4" /> Input Konsumsi</Button>
                    </div>
                </header>
                {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                <section aria-label="Consumption statistics" className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                    {[
                        ['Total Paket', totals.packets.toLocaleString('id-ID'), 'text-teal-700 dark:text-teal-400'],
                        ['Subtotal', money(totals.subtotal), 'text-blue-700 dark:text-blue-400'],
                        ['Pajak', money(totals.tax), 'text-amber-700 dark:text-amber-400'],
                        ['Grand Total', money(totals.total), 'text-emerald-700 dark:text-emerald-400'],
                    ].map(([label, value, color]) => <Card key={label}>
                        <CardContent className="space-y-1 p-4">
                            <p className="text-muted-foreground text-sm">{label}</p>
                            <p className={`text-xl font-semibold ${color}`}>{value}</p>
                        </CardContent>
                    </Card>)}
                </section>
                <Card>
                    <div className="border-b px-4 pb-4 sm:px-6">
                        <h2 className="mb-3 font-semibold">Consumption Recap</h2>
                        <form onSubmit={filter} className="flex flex-wrap items-end gap-3">
                            <label className="grid gap-1 text-sm">Periode
                                <Select value={selectedRange} onValueChange={value => { if (value) setSelectedRange(value); }}>
                                    <SelectTrigger aria-label="Rentang" className="w-full"><SelectValue /></SelectTrigger>
                                    <SelectContent>{ranges.map(([value, label]) => <SelectItem key={value} value={value}>{label}</SelectItem>)}</SelectContent>
                                </Select>
                            </label>
                            {selectedRange === 'custom' && <>
                                <label className="grid gap-1 text-sm">Dari<Input required type="date" value={start} onChange={(e) => setStart(e.target.value)} /></label>
                                <label className="grid gap-1 text-sm">Sampai<Input required type="date" min={start} value={end} onChange={(e) => setEnd(e.target.value)} /></label>
                            </>}
                            <Button type="submit" variant="outline">Terapkan</Button>
                        </form>
                    </div>
                    <CardContent className="pt-4">
                        {view.controls}
                        {can_manage && <div className="mb-3 flex flex-wrap items-center gap-2 text-sm">
                            <label className="flex items-center gap-2"><Checkbox  checked={allSelected} onCheckedChange={toggleAll} disabled={!view.total} /> Pilih semua hasil ({view.total})</label>
                            {selected.length > 0 && <>
                            <span>{selected.length} dipilih dari seluruh halaman</span>
                            <Button variant="outline" size="sm" onClick={() => setAction({ action: 'paid', bulk: true })}>Tandai Sudah Bayar</Button>
                            {can_delete && <Button variant="outline" size="sm" onClick={() => setAction({ action: 'delete', bulk: true })}>Hapus Terpilih</Button>}
                            <Button variant="ghost" size="sm" onClick={() => setSelected([])}>Batal Pilih</Button>
                            </>}
                        </div>}
                        <div className="min-w-0 rounded-xl border">
                            <Table className="w-full text-left text-sm">
                                <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                    {['#', 'Kode', 'Tanggal & Jam', 'Restoran', 'Penerima', 'Paket', 'Harga/Paket', 'Subtotal', 'Pajak', 'Total', 'KTP', 'Status', 'Aksi'].map((label) =>
                                        label !== '#' ? view.heading(label) : <TableHead key={label} className="whitespace-nowrap px-4 py-3 font-semibold">{label === '#' && can_manage && <Checkbox aria-label="Pilih semua konsumsi" className="mr-2"  checked={allSelected} onCheckedChange={toggleAll} disabled={!view.total} />}{label}</TableHead>)}
                                </TableRow></TableHeader>
                                <TableBody className="divide-y">
                                    {view.total === 0 ? <TableRow><TableCell colSpan={13} className="text-muted-foreground px-4 py-8 text-center">Tidak ada konsumsi pada periode ini.</TableCell></TableRow> :
                                        view.rows.map((item, index) => <TableRow key={item.id}>
                                            {[view.offset + index + 1, item.code, item.date + ' ' + item.time, item.restaurant, item.recipient, item.packets,
                                                money(item.price), money(item.subtotal), Number(item.tax_percentage) + '% · ' + money(item.tax), money(item.total)].map((value, i) =>
                                                <TableCell key={i} className="whitespace-nowrap px-4 py-3">{i === 0 && can_manage && <Checkbox aria-label={`Pilih konsumsi ${item.code}`} className="mr-2"  checked={selected.includes(item.id)} onCheckedChange={() => toggle(item.id)} />}{value}</TableCell>)}
                                            <TableCell className="px-4 py-3">{item.has_local_file ? <a className="text-primary inline-flex items-center gap-1" href={`/dashboard/restaurant-consumptions/${item.id}/file`} target="_blank" rel="noreferrer"><FileImage className="size-4" /> Lihat</a> : item.has_legacy_file ? <span className="text-muted-foreground whitespace-nowrap text-xs">Berkas lama belum tersedia</span> : '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">
                                                <Badge variant="secondary">{labels[item.status] ?? item.status}</Badge>
                                                {item.status === 'paid' && item.paid_by_name && item.paid_at && <div className="text-muted-foreground mt-1 text-xs">
                                                    Dibayar oleh <strong>{item.paid_by_name}</strong><br />{paymentDate(item.paid_at)}
                                                </div>}
                                            </TableCell>
                                            <TableCell className="px-4 py-3"><div className="flex gap-2">
                                                {item.can_edit && <Button variant="outline" size="sm" onClick={() => edit(item)}><Pencil className="size-3.5" /> Edit</Button>}
                                                {can_manage && <>
                                                    {item.status === 'pending' && <Button variant="outline" size="sm" onClick={() => setAction({ id: item.id, action: 'approve' })}>Approve</Button>}
                                                    {['pending', 'approved'].includes(item.status) && <Button variant="outline" size="sm" onClick={() => setAction({ id: item.id, action: 'paid' })}>Paid</Button>}
                                                    {can_delete && <Button variant="outline" size="sm" onClick={() => setAction({ id: item.id, action: 'delete' })}>Hapus</Button>}
                                                </>}
                                            </div></TableCell>
                                        </TableRow>)}
                                </TableBody>
                            </Table>
                        </div>
                    </CardContent>
                </Card>
            </main>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="max-h-[90dvh] overflow-y-auto">
                    <DialogHeader><DialogTitle>{editing === null ? 'Input Consumption' : 'Edit Consumption'}</DialogTitle>
                        <DialogDescription>Penerima {editing === null ? recipient : consumptions.find(item=>item.id===editing)?.recipient}. Harga dan pajak mengikuti pengaturan restoran.</DialogDescription></DialogHeader>
                    <form onSubmit={submit} className="space-y-4">
                        <label className="grid gap-1.5 text-sm font-medium">Restoran
                            <Select required value={form.data.restaurant_id ? String(form.data.restaurant_id) : null}
                                onValueChange={value => form.setData('restaurant_id', Number(value))}>
                                <SelectTrigger aria-label="Restoran" className="w-full"><SelectValue placeholder="Pilih restoran" /></SelectTrigger>
                                <SelectContent>{restaurants.map(r => <SelectItem key={r.id} value={String(r.id)}>{r.name}</SelectItem>)}</SelectContent>
                            </Select>
                            {form.errors.restaurant_id && <span className="text-destructive">{form.errors.restaurant_id}</span>}
                        </label>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <label className="grid gap-1.5 text-sm font-medium">Tanggal<Input required type="date" value={form.data.delivery_date} onChange={(e) => form.setData('delivery_date', e.target.value)} /></label>
                            <label className="grid gap-1.5 text-sm font-medium">Jam<Input required type="time" value={form.data.delivery_time} onChange={(e) => form.setData('delivery_time', e.target.value)} /></label>
                        </div>
                        <label className="grid gap-1.5 text-sm font-medium">Jumlah Paket
                            <Input required type="number" min={1} max={1000} value={form.data.packet_count} onChange={(e) => form.setData('packet_count', Number(e.target.value))} />
                        </label>
                        <div className="bg-muted rounded-xl p-3 text-sm">
                            <p>Harga {money(restaurant?.price ?? 0)} · Pajak {restaurant?.tax ?? 0}%</p>
                            <p>Subtotal {money(subtotal)} · Pajak {money(tax)}</p><p className="font-semibold">Total {money(subtotal + tax)}</p>
                        </div>
                        <IdentityPhotoField label="Foto KTP" required={editing === null} image={form.data.ktp_file}
                            disabled={form.processing} onChange={file => form.setData('ktp_file', file)} />
                        {form.data.ktp_file && <p className="text-muted-foreground break-all text-xs">{form.data.ktp_file.name} · {(form.data.ktp_file.size/1024).toFixed(1)} KB</p>}
                        {(['delivery_date','delivery_time','packet_count','notes'] as const).map(key=>form.errors[key] && <p role="alert" key={key} className="text-destructive text-sm">{form.errors[key]}</p>)}
                        {form.errors.ktp_file && <p role="alert" className="text-destructive text-sm">{form.errors.ktp_file}</p>}
                        <label className="grid gap-1.5 text-sm font-medium">Catatan
                            <Textarea maxLength={1000} value={form.data.notes} onChange={(e) => form.setData('notes', e.target.value)} />
                        </label>
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button>
                            <Button type="submit" disabled={form.processing || !restaurant}>Simpan</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
            <Dialog open={!!action} onOpenChange={(value) => { if (!value) setAction(null); }}>
                <DialogContent>
                    <DialogHeader><DialogTitle>Konfirmasi</DialogTitle><DialogDescription>
                        {action?.bulk && <span className="block">Tindakan ini mencakup {selected.length} baris di seluruh halaman. {selected.filter(id=>!view.filtered.some(r=>r.id===id)).length} di luar hasil pencarian.</span>}
                        {action?.action === 'delete' ? 'Hapus catatan konsumsi ini?' : action?.action === 'paid' ? 'Tandai konsumsi sudah dibayar?' : 'Setujui konsumsi ini?'}
                    </DialogDescription></DialogHeader>
                    <DialogFooter><Button variant="outline" onClick={() => setAction(null)}>Batal</Button><Button onClick={confirmAction}>Konfirmasi</Button></DialogFooter>
                </DialogContent>
            </Dialog>
        </AppShell>
    </>;
}
