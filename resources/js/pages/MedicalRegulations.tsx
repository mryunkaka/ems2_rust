import { HospitalName } from '@/components/hospital';
import { useSearchableTable } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, useForm, usePage } from '@inertiajs/react';
import { ClipboardList, Pencil, Plus } from 'lucide-react';
import { Fragment, useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Regulation = {
    id: number; category: string; code: string; name: string; location: string | null;
    price_type: string; price_min: number; price_max: number;
    cash_amount: number; cash_max_amount: number; billing_amount: number; billing_max_amount: number;
    payment_type: string; duration_minutes: number | null; notes: string | null; is_active: boolean;
};
type RegulationForm = {
    return_to?: 'ems-regulations'; return_unit?: string;
    category: string; code: string; name: string; location: string; cash_amount: number; cash_max_amount: number;
    billing_amount: number; billing_max_amount: number; duration_minutes: number | null; notes: string; is_active: boolean;
};
type Props = { regulations: Regulation[]; can_manage: boolean; embedded?: boolean; unit?: string };

const emptyForm: RegulationForm = {
    category: '', code: '', name: '', location: '', cash_amount: 0, cash_max_amount: 0,
    billing_amount: 0, billing_max_amount: 0, duration_minutes: null, notes: '', is_active: true,
};
const amountFields = [
    ['cash_amount', 'Cash minimum'], ['cash_max_amount', 'Cash maksimum'],
    ['billing_amount', 'Billing minimum'], ['billing_max_amount', 'Billing maksimum'],
] as const;

export default function MedicalRegulations({ regulations, can_manage, embedded = false, unit }: Props) {
    const Shell = embedded ? Fragment : AppShell;
    const Container = embedded ? 'section' : 'main';
    const [open, setOpen] = useState(false);
    const [manualCode, setManualCode] = useState<string | null>(null);
    const [editing, setEditing] = useState<Regulation | null>(null);
    const form = useForm<RegulationForm>(emptyForm);
    const { status } = usePage<{ status?: string }>().props;
    const list=useSearchableTable(regulations,{
        Kategori:r=>r.category,Kode:r=>r.code,Nama:r=>r.name,Harga:r=>r.price_min,Status:r=>r.is_active?'Aktif':'Nonaktif',
    },'Cari kategori, kode, layanan, lokasi, atau tarif',r=>[r.location,r.notes,r.payment_type,priceLabel(r)]);
    const {cash_amount:cash,cash_max_amount:cashMax,billing_amount:billing,billing_max_amount:billingMax}=form.data;
    const minimum=cash+billing;
    const isRange=cashMax>0 || billingMax>0;
    const maximum=(cashMax || cash)+(billingMax || billing);
    const priceError=cashMax>0 && cashMax<cash ? 'Cash maksimum lebih kecil dari minimum.' :
        billingMax>0 && billingMax<billing ? 'Billing maksimum lebih kecil dari minimum.' :
        Math.max(minimum,maximum)>2147483647 ? 'Total tarif melebihi batas penyimpanan.' : '';

    function openForm(item?: Regulation) {
        setEditing(item ?? null);
        setManualCode(null);
        form.clearErrors();
        if (!item) form.setData(emptyForm);
        else {
            const legacy = item.cash_amount === 0 && item.billing_amount === 0;
            const billing = item.payment_type !== 'CASH';
            form.setData({
                category: item.category, code: item.code, name: item.name, location: item.location ?? '',
                cash_amount: legacy && !billing ? item.price_min : item.cash_amount,
                cash_max_amount: legacy && !billing ? item.price_max : item.cash_max_amount,
                billing_amount: legacy && billing ? item.price_min : item.billing_amount,
                billing_max_amount: legacy && billing ? item.price_max : item.billing_max_amount,
                duration_minutes: item.duration_minutes, notes: item.notes ?? '', is_active: item.is_active,
            });
        }
        setOpen(true);
    }

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (priceError || form.processing) return;
        form.transform(data => ({ ...data, code: editing?.code ?? manualCode ?? code, return_to: embedded ? 'ems-regulations' : undefined, return_unit: embedded ? unit : undefined }));
        form.post(editing ? `/dashboard/medical-regulations/${editing.id}/update` : '/dashboard/medical-regulations', {
            preserveScroll: true, onSuccess: () => setOpen(false),
        });
    }

    const code = [form.data.category, form.data.name, form.data.location]
        .map((part) => part.trim().toUpperCase().replace(/[^A-Z0-9]+/g, '_').replace(/^_+|_+$/g, ''))
        .filter(Boolean).join('_').slice(0, 50);

    return (
        <>
            {!embedded && <Head title="Medical Regulations" />}
            <Shell>
                <Container className={embedded ? "w-full space-y-5" : "bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6"}>
                    <header className="flex flex-wrap items-end justify-between gap-4">
                        <div className="space-y-1">
                            <p className="text-muted-foreground flex items-center gap-2 text-sm"><ClipboardList className="size-4" /> <HospitalName /> Hospital</p>
                            <h1 className="text-2xl font-semibold tracking-tight">Medical Regulations</h1>
                            <p className="text-muted-foreground text-sm">Kelola kategori, tarif, dan durasi layanan medis.</p>
                        </div>
                        {can_manage && <Button onClick={() => openForm()}><Plus className="size-4" /> Tambah Regulasi</Button>}
                    </header>
                    {!embedded && status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                    <Card>
                        <div className="flex flex-wrap items-center justify-between gap-3 border-b px-6 pb-4">
                            <h2 className="font-semibold">Regulation List</h2>
                        </div>
                        <CardContent className="pt-5">{list.controls}
                            <div className="min-w-0 rounded-xl border">
                                <Table className="w-full min-w-[46rem] text-left text-sm">
                                    <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                        {['Kategori', 'Kode', 'Nama', 'Harga', 'Status', 'Aksi'].map(list.heading)}
                                    </TableRow></TableHeader>
                                    <TableBody className="divide-y">
                                        {list.total === 0 ? <TableRow><TableCell colSpan={6} className="text-muted-foreground px-4 py-8 text-center">Tidak ada regulasi ditemukan.</TableCell></TableRow> : list.rows.map((item) => <TableRow key={item.id}>
                                            <TableCell className="px-4 py-3">{item.category}</TableCell><TableCell className="whitespace-nowrap px-4 py-3 font-mono text-xs">{item.code}</TableCell>
                                            <TableCell className="px-4 py-3 font-medium">{item.name}{item.location && <p className="text-muted-foreground text-xs font-normal">{item.location}</p>}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{priceLabel(item)}{item.duration_minutes!=null && <p className="text-xs text-muted-foreground">{item.duration_minutes} menit</p>}</TableCell>
                                            <TableCell className="px-4 py-3"><Badge variant={item.is_active ? 'secondary' : 'outline'}>{item.is_active ? 'Aktif' : 'Nonaktif'}</Badge></TableCell>
                                            <TableCell className="px-4 py-3">{can_manage ? <Button variant="outline" size="sm" onClick={() => openForm(item)}><Pencil className="size-3.5" /> Edit</Button> : '—'}</TableCell>
                                        </TableRow>)}
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>
                </Container>
                <Dialog open={open} onOpenChange={setOpen}>
                    <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
                        <DialogHeader><DialogTitle>{editing ? 'Edit Regulasi Medis' : 'Tambah Regulasi Medis'}</DialogTitle><DialogDescription>Atur tarif tunai dan billing, lokasi, serta status regulasi.</DialogDescription></DialogHeader>
                        <form onSubmit={submit} className="space-y-4">
                            <div className="grid gap-3 sm:grid-cols-2">
                                <label className="grid gap-1.5 text-sm font-medium">Kategori<Input required maxLength={50} value={form.data.category} onChange={(e) => form.setData('category', e.target.value)} /></label>
                                <label className="grid gap-1.5 text-sm font-medium">Nama<Input required maxLength={100} value={form.data.name} onChange={(e) => form.setData('name', e.target.value)} /></label>
                                <label className="grid gap-1.5 text-sm font-medium">Lokasi<Input maxLength={50} value={form.data.location} onChange={(e) => form.setData('location', e.target.value)} /></label>
                                <label className="grid gap-1.5 text-sm font-medium">Kode
                                    <Input required readOnly={!!editing} maxLength={50} value={editing?.code ?? manualCode ?? code}
                                        placeholder="Otomatis terisi" onChange={e => setManualCode(e.target.value.toUpperCase()
                                            .replace(/[^A-Z0-9_]/g, '_').replace(/_+/g, '_').replace(/^_+|_+$/g, '').slice(0, 50))} />
                                </label>
                                {amountFields.map(([key, label]) => <label key={key} className="grid gap-1.5 text-sm font-medium">{label}<Input type="number" min={0} max={2147483647} required value={form.data[key]} onChange={(e) => form.setData(key, Number(e.target.value))} /></label>)}
                                <label className="grid gap-1.5 text-sm font-medium">Durasi (menit)<Input type="number" min={0} value={form.data.duration_minutes ?? ''} onChange={(e) => form.setData('duration_minutes', e.target.value === '' ? null : Number(e.target.value))} /></label>
                            </div>
                            <div className="rounded-lg border p-3 text-sm" aria-live="polite">
                                {priceError ? <p className="text-destructive">{priceError}</p> :
                                    <p className="font-medium">Tarif {isRange?'rentang':'tetap'} · {money(minimum)}{isRange && ' – '+money(maximum)}</p>}
                                <p className="text-muted-foreground">Isi maksimum dengan 0 jika tarif komponen tersebut tetap.</p>
                            </div>
                            <label className="grid gap-1.5 text-sm font-medium">Catatan<Textarea value={form.data.notes} onChange={(e) => form.setData('notes', e.target.value)} /></label>
                            <label className="flex items-center gap-2 text-sm font-medium"><Checkbox  className="accent-primary" checked={form.data.is_active} onCheckedChange={(e) => form.setData('is_active', e)} /> Aktif</label>
                            {Object.entries(form.errors).map(([field, error]) => <p key={field} role="alert" className="text-destructive text-sm">{error}</p>)}
                            <DialogFooter><Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button><Button type="submit" disabled={form.processing || !!priceError}>{form.processing ? 'Menyimpan…' : 'Simpan'}</Button></DialogFooter>
                        </form>
                    </DialogContent>
                </Dialog>
            </Shell>
        </>
    );
}

function money(value: number) {
    return `$${value.toLocaleString('en-US')}`;
}

function priceLabel(item: Regulation) {
    const part = (label: string, min: number, max: number) => min || max ? `${label} ${money(min)}${max ? ` – ${money(max)}` : ''}` : '';
    const parts = [part('Cash', item.cash_amount, item.cash_max_amount), part('Billing', item.billing_amount, item.billing_max_amount)].filter(Boolean);
    return parts.length ? parts.join(' + ') : `${money(item.price_min)}${item.price_type === 'RANGE' ? ` – ${money(item.price_max)}` : ''}`;
}
