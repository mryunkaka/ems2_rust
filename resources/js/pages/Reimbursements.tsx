import { HospitalName } from '@/components/hospital';
import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { FileImage, Plus, ReceiptText } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Item = { id: number; name: string; qty: number; price: string; amount: string; has_receipt: boolean; local_receipt: boolean };
type Reimbursement = {
    id: number; code: string; date: string; source_type: string; source_name: string; creator: string;
    status: string; paid_by: string | null; paid_at: string | null; total: string; can_delete: boolean; items: Item[];
};
type Props = { reimbursements: Reimbursement[]; range: string; from: string | null; to: string | null; can_pay: boolean; can_delete: boolean };
const types = ['instansi', 'restoran', 'toko', 'vendor', 'lainnya'];
const empty = { billing_source_type: 'instansi', billing_source_name: '', item_name: '', qty: 1, price: '', receipt_file: null as File | null };
function money(value: string | number) { return '$' + Number(value).toLocaleString('en-US', { maximumFractionDigits: 2 }); }
function dateLabel(value: string) {
    const date = new Date(value.replace(' ', 'T'));
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString('id-ID', { dateStyle: 'medium', timeStyle: 'short' });
}

export default function Reimbursements({ reimbursements, range, from, to, can_pay, can_delete }: Props) {
    const [search,setSearch] = useState('');
    const columns: Record<string,(r:Reimbursement)=>string|number|null> = {
        Tanggal:r=>r.date,Kode:r=>r.code,Sumber:r=>r.source_name,'Diajukan Oleh':r=>r.creator,
        Status:r=>r.status,Total:r=>Number(r.total),'Dibayar Oleh':r=>r.paid_by,
    };
    const view = useTableView(reimbursements.filter(r=>[r.date,r.code,r.source_name,r.source_type,r.creator,r.status,r.total,r.paid_by,
        ...r.items.map(item=>item.name)].join(' ').toLowerCase().includes(search.trim().toLowerCase())),columns,10);
    const [preview,setPreview] = useState<Item|null>(null);
    const [processing,setProcessing] = useState(false);
    const [actionError,setActionError] = useState('');
    const [open, setOpen] = useState(false);
    const [period, setPeriod] = useState(range);
    const [start, setStart] = useState(from ?? '');
    const [end, setEnd] = useState(to ?? '');
    const [action, setAction] = useState<{ id: number; kind: 'pay' | 'delete'; code: string } | null>(null);
    const form = useForm({ ...empty });
    const { status } = usePage<{ status?: string }>().props;
    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const file = form.data.receipt_file;
        if (file && (!['image/png','image/jpeg'].includes(file.type) || file.size > 8 * 1024 * 1024)) {
            form.setError('receipt_file','Pilih JPG atau PNG maksimal 8 MB.');
            return;
        }
        form.post('/dashboard/reimbursements', { forceFormData: true, preserveScroll: true, onSuccess: () => { setOpen(false); form.reset(); } });
    }
    function filter(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        router.get('/dashboard/reimbursements', { range: period, ...(period === 'custom' ? { from: start, to: end } : {}) });
    }
    function confirm() {
        if (!action || processing) return;
        setProcessing(true);
        setActionError('');
        router.post(`/dashboard/reimbursements/${action.id}/${action.kind}`, {}, { preserveScroll: true, onSuccess: () => setAction(null),
            onError: errors=>setActionError(String(Object.values(errors)[0] ?? 'Tindakan gagal.')),onFinish:()=>setProcessing(false) });
    }
    return <>
        <Head title="Reimbursement" />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="flex flex-wrap items-end justify-between gap-3">
                    <div className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm"><ReceiptText className="size-4" /> <HospitalName /> Hospital</p>
                        <h1 className="text-2xl font-semibold tracking-tight">Reimbursement</h1>
                        <p className="text-muted-foreground text-sm">Ajukan penggantian biaya dan pantau status pembayaran.</p>
                    </div>
                    <Button onClick={() => { form.clearErrors(); form.reset(); setOpen(true); }}><Plus className="size-4" /> Input Reimbursement</Button>
                </header>
                {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                <Card>
                    <div className="border-b px-4 pb-4 sm:px-6">
                        <h2 className="mb-3 font-semibold">Reimbursement Recap</h2>
                        <form onSubmit={filter} className="flex flex-wrap items-end gap-3">
                            <label className="grid gap-1 text-sm">Periode
                                <FormSelect className={nativeSelectClass()} value={period} onValueChange={selectedValue => setPeriod(selectedValue)}>
                                    {[["today","Hari Ini"],["yesterday","Kemarin"],["last7","7 Hari Terakhir"],["week1","3 Minggu Lalu"],["week2","2 Minggu Lalu"],["week3","Minggu Lalu"],["week4","Minggu Ini"],["month1","Bulan Ini"]].map(([value,label]) => <option key={value} value={value}>{label}</option>)}
                                    <option value="custom">Custom</option>
                                </FormSelect>
                            </label>
                            {period === 'custom' && <>
                                <label className="grid gap-1 text-sm">Dari<Input required type="date" value={start} onChange={(e) => setStart(e.target.value)} /></label>
                                <label className="grid gap-1 text-sm">Sampai<Input required type="date" min={start} value={end} onChange={(e) => setEnd(e.target.value)} /></label>
                            </>}
                            <Button variant="outline" type="submit">Terapkan</Button>
                        </form>
                    </div>
                    <CardContent className="space-y-3 pt-4">
                        <Input type="search" aria-label="Cari reimbursement" placeholder="Cari kode, sumber, item, atau pengaju" value={search}
                            onChange={e=>{setSearch(e.target.value);view.reset();}} />
                        <TablePagination {...view} />
                        <div className="min-w-0 rounded-xl border">
                            <Table className="w-full text-left text-sm">
                                <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                    {['#', 'Tanggal', 'Kode', 'Sumber', 'Diajukan Oleh', 'Status', 'Bukti', 'Total', 'Dibayar Oleh', 'Aksi'].map((label) =>
                                        <SortHeading key={label} label={label} column={columns[label]?label:undefined} sort={view.sort} onSort={view.changeSort} />)}
                                </TableRow></TableHeader>
                                <TableBody className="divide-y">
                                    {!view.total ? <TableRow><TableCell colSpan={10} className="text-muted-foreground px-4 py-8 text-center">Tidak ada reimbursement pada periode ini.</TableCell></TableRow> :
                                        view.rows.map((item, i) => <TableRow key={item.code}>
                                            <TableCell className="px-4 py-3">{(view.page-1)*view.size+i+1}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{dateLabel(item.date)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3 font-medium">{item.code}</TableCell>
                                            <TableCell className="px-4 py-3"><p>{item.source_name}</p><p className="text-muted-foreground text-xs">{item.source_type}</p>
                                                {item.items.map((line) => <p key={line.id} className="text-muted-foreground text-xs">{line.name} · {line.qty} × {money(line.price)}</p>)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.creator}</TableCell>
                                            <TableCell className="px-4 py-3"><Badge variant="secondary">{item.status.toUpperCase()}</Badge></TableCell>
                                            <TableCell className="px-4 py-3">{item.items.some((line) => line.local_receipt) ?
                                                item.items.filter((line) => line.local_receipt).map((line) => <Button key={line.id} type="button" variant="ghost" onClick={()=>setPreview(line)}><FileImage className="size-4" /> Lihat {line.name}</Button>) :
                                                item.items.some((line) => line.has_receipt) ? 'Bukti lama tidak tersedia' : '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{money(item.total)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.paid_by ? <>{item.paid_by}{item.paid_at && <p className="text-muted-foreground text-xs">{dateLabel(item.paid_at)}</p>}</> : '—'}</TableCell>
                                            <TableCell className="px-4 py-3"><div className="flex gap-2">
                                                {can_pay && item.status === 'submitted' && <Button size="sm" variant="outline" onClick={() => setAction({ id: item.id, kind: 'pay', code: item.code })}>Bayar</Button>}
                                                {can_delete && item.can_delete && <Button size="sm" variant="outline" onClick={() => setAction({ id: item.id, kind: 'delete', code: item.code })}>Hapus</Button>}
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
                    <DialogHeader><DialogTitle>Input Reimbursement</DialogTitle><DialogDescription>Isi sumber tagihan dan rincian biaya.</DialogDescription></DialogHeader>
                    <form onSubmit={submit} className="space-y-4">
                        <label className="grid gap-1.5 text-sm font-medium">Jenis Sumber
                            <FormSelect className={nativeSelectClass()} value={form.data.billing_source_type}
                                onValueChange={selectedValue => form.setData('billing_source_type', selectedValue)}>
                                {types.map((type) => <option key={type} value={type}>{type}</option>)}
                            </FormSelect>
                        </label>
                        {(['billing_source_name', 'item_name', 'price'] as const).map((key) => <label key={key} className="grid gap-1.5 text-sm font-medium">
                            {key === 'billing_source_name' ? 'Nama Sumber' : key === 'item_name' ? 'Nama Item' : 'Harga'}
                            <Input required maxLength={key==='price'?18:255} type={key === 'price' ? 'number' : 'text'} min={key === 'price' ? 0 : undefined}
                                step={key === 'price' ? '0.01' : undefined} value={form.data[key]} onChange={(e) => form.setData(key, e.target.value)} />
                            {form.errors[key] && <span className="text-destructive">{form.errors[key]}</span>}
                        </label>)}
                        <label className="grid gap-1.5 text-sm font-medium">Jumlah
                            <Input required type="number" min={1} max={100000} value={form.data.qty} onChange={(e) => form.setData('qty', Number(e.target.value))} />
                            {form.errors.qty && <span className="text-destructive">{form.errors.qty}</span>}
                        </label>
                        <label className="grid gap-1.5 text-sm font-medium">Bukti (opsional)
                            <Input type="file" accept="image/png,image/jpeg" onChange={(e) => { form.clearErrors('receipt_file'); form.setData('receipt_file', e.target.files?.[0] ?? null); }} />
                            <span className="text-muted-foreground break-all text-xs">{form.data.receipt_file ?
                                form.data.receipt_file.name+' · '+(form.data.receipt_file.size/1024).toFixed(1)+' KB' : 'JPG atau PNG, maksimal 8 MB'}</span>
                            {form.errors.receipt_file && <span className="text-destructive">{form.errors.receipt_file}</span>}
                        </label>
                        <p className="bg-muted rounded-xl p-3 text-sm font-semibold">Total {money(Number(form.data.price || 0) * form.data.qty)}</p>
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button>
                            <Button type="submit" disabled={form.processing}>Simpan</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
            <Dialog open={!!preview} onOpenChange={open=>{if(!open)setPreview(null);}}>
                <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
                    <DialogHeader><DialogTitle>Bukti pembayaran</DialogTitle>
                        <DialogDescription>{preview?.name} · {preview?.qty} × {money(preview?.price ?? 0)}</DialogDescription>
                    </DialogHeader>
                    {preview && <>
                        <img className="max-h-[62vh] w-full object-contain" alt={'Bukti '+preview.name} src={`/dashboard/reimbursements/${preview.id}/receipt`} />
                        <a target="_blank" className="text-primary underline" rel="noreferrer" href={`/dashboard/reimbursements/${preview.id}/receipt`}>Buka bukti di tab baru</a>
                    </>}
                </DialogContent>
            </Dialog>
            <Dialog open={!!action} onOpenChange={(value) => { if (!value && !processing) {setAction(null);setActionError('');} }}>
                <DialogContent>
                    <DialogHeader><DialogTitle>Konfirmasi</DialogTitle><DialogDescription>
                        {action?.kind === 'delete' ? 'Hapus permanen' : 'Tandai sudah dibayar'} {action?.code}?
                    </DialogDescription></DialogHeader>
                    {actionError && <p role="alert" className="text-destructive">{actionError}</p>}
                    <DialogFooter><Button disabled={processing} variant="outline" onClick={() => {setAction(null);setActionError('');}}>Batal</Button><Button disabled={processing} onClick={confirm}>Konfirmasi</Button></DialogFooter>
                </DialogContent>
            </Dialog>
        </AppShell>
    </>;
}
