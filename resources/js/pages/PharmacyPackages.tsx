import { useSearchableTable } from '@/components/table-pagination';
import { ChoiceField, hospitalUnits } from '@/components/choice-field';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Pencil, Pill, Plus } from 'lucide-react';
import { Fragment, useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type PharmacyPackage = {
    id: number;
    name: string;
    bandage_qty: number;
    ifaks_qty: number;
    painkiller_qty: number;
    price: number;
};

type PackageForm = Omit<PharmacyPackage, 'id'> & { unit: string; return_to?: 'ems-regulations' };
type Props = { packages: PharmacyPackage[]; unit: string; can_manage: boolean; can_choose_unit: boolean; embedded?: boolean };

const emptyPackage = { name: '', bandage_qty: 0, ifaks_qty: 0, painkiller_qty: 0, price: 0 };
const quantities = [
    ['bandage_qty', 'Bandage'],
    ['ifaks_qty', 'IFAKS'],
    ['painkiller_qty', 'Painkiller'],
    ['price', 'Harga'],
] as const;

export default function PharmacyPackages({ packages, unit, can_manage, can_choose_unit, embedded = false }: Props) {
    const Shell = embedded ? Fragment : AppShell;
    const Container = embedded ? 'section' : 'main';
    const [open, setOpen] = useState(false);
    const [editingId, setEditingId] = useState<number | null>(null);
    const list=useSearchableTable(packages,{
        Nama:p=>p.name,Bandage:p=>p.bandage_qty,IFAKS:p=>p.ifaks_qty,Painkiller:p=>p.painkiller_qty,Harga:p=>p.price,
    },'Cari nama paket, jumlah, atau harga',p=>['$'+p.price.toLocaleString('en-US')]);
    const form = useForm<PackageForm>({ ...emptyPackage, unit });
    const { status } = usePage<{ status?: string }>().props;

    function openForm(item?: PharmacyPackage) {
        setEditingId(item?.id ?? null);
        form.clearErrors();
        form.setData(item ? {
            name: item.name, bandage_qty: item.bandage_qty, ifaks_qty: item.ifaks_qty,
            painkiller_qty: item.painkiller_qty, price: item.price, unit,
        } : { ...emptyPackage, unit });
        setOpen(true);
    }

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.transform(data => ({ ...data, return_to: embedded ? 'ems-regulations' : undefined }));
        form.post(editingId === null ? '/dashboard/pharmacy-packages' : `/dashboard/pharmacy-packages/${editingId}/update`, {
            preserveScroll: true,
            onSuccess: () => setOpen(false),
        });
    }

    return (
        <>
            {!embedded && <Head title="Pharmacy Package Regulations" />}
            <Shell>
                <Container className={embedded ? "w-full space-y-5" : "bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6"}>
                    <header className="flex flex-wrap items-end justify-between gap-4">
                        <div className="space-y-1">
                            <p className="text-muted-foreground flex items-center gap-2 text-sm"><Pill className="size-4" /> {unit === 'alta' ? 'Alta' : 'Roxwood'} Hospital</p>
                            <h1 className="text-2xl font-semibold tracking-tight">Pharmacy Package Regulations</h1>
                            <p className="text-muted-foreground text-sm">Kelola isi dan harga paket farmasi.</p>
                        </div>
                        {can_manage && <Button onClick={() => openForm()}><Plus className="size-4" /> Tambah Regulasi Baru</Button>}
                    </header>
                    {!embedded && status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                    <Card>
                        <div className="flex flex-wrap items-center justify-between gap-3 border-b px-6 pb-4">
                            <h2 className="font-semibold">Package List</h2>
                            {can_choose_unit && <label className="flex items-center gap-2 text-sm">Unit
                                <ChoiceField label="Unit" value={unit} options={hospitalUnits} disabled={form.processing}
                                    onChange={next => {
                                        if (form.isDirty && !window.confirm('Pindah unit dan tinggalkan perubahan paket yang belum disimpan?')) return;
                                        router.get(embedded ? '/dashboard/ems-regulations' : '/dashboard/pharmacy-packages', { unit: next });
                                    }} />
                            </label>}
                        </div>
                        <CardContent className="pt-5">{list.controls}
                            <div className="min-w-0 rounded-xl border">
                                <Table className="w-full min-w-[36rem] text-left text-sm">
                                    <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                        {['Nama', 'Bandage', 'IFAKS', 'Painkiller', 'Harga', 'Aksi'].map(list.heading)}
                                    </TableRow></TableHeader>
                                    <TableBody className="divide-y">
                                        {!list.total ? <TableRow><TableCell colSpan={6} className="text-muted-foreground px-4 py-8 text-center">Tidak ada paket yang sesuai.</TableCell></TableRow> : list.rows.map((item) => <TableRow key={item.id}>
                                            <TableCell className="whitespace-nowrap px-4 py-3 font-medium">{item.name}</TableCell>
                                            <TableCell className="px-4 py-3">{item.bandage_qty}</TableCell><TableCell className="px-4 py-3">{item.ifaks_qty}</TableCell><TableCell className="px-4 py-3">{item.painkiller_qty}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">${item.price.toLocaleString('en-US')}</TableCell>
                                            <TableCell className="px-4 py-3">{can_manage ? <Button variant="outline" size="sm" onClick={() => openForm(item)}><Pencil className="size-3.5" /> Edit</Button> : '—'}</TableCell>
                                        </TableRow>)}
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>
                </Container>
                <Dialog open={open} onOpenChange={setOpen}>
                    <DialogContent>
                        <DialogHeader><DialogTitle>{editingId === null ? 'Tambah Regulasi Baru' : 'Edit Regulasi Paket'}</DialogTitle><DialogDescription>Isi jumlah item dan harga paket farmasi.</DialogDescription></DialogHeader>
                        <form onSubmit={submit} className="space-y-4">
                            <label className="grid gap-1.5 text-sm font-medium">Nama
                                <Input value={form.data.name} maxLength={100} required onChange={(event) => form.setData('name', event.target.value)} />
                                {form.errors.name && <span className="text-destructive text-xs">{form.errors.name}</span>}
                            </label>
                            <div className="grid gap-3 sm:grid-cols-2">
                                {quantities.map(([key, label]) => <label key={key} className="grid gap-1.5 text-sm font-medium">{label}
                                    <Input type="number" min={0} max={2147483647} required value={form.data[key]} onChange={(event) => form.setData(key, Number(event.target.value))} />
                                    {form.errors[key] && <span className="text-destructive text-xs">{form.errors[key]}</span>}
                                </label>)}
                            </div>
                            <DialogFooter><Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button><Button type="submit" disabled={form.processing}>{form.processing ? 'Menyimpan…' : 'Simpan'}</Button></DialogFooter>
                        </form>
                    </DialogContent>
                </Dialog>
            </Shell>
        </>
    );
}
