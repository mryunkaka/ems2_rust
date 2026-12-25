import { HospitalName } from '@/components/hospital';
import { useSearchableTable } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Pencil, Plus, Trash2, Utensils } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Restaurant = {
    id: number; restaurant_name: string; price_per_packet: string; tax_percentage: string;
    is_active: boolean; created_at: string;
};
type Props = { restaurants: Restaurant[]; can_manage: boolean };
const empty = { restaurant_name: '', price_per_packet: '', tax_percentage: '5', is_active: true };

export default function RestaurantSettings({ restaurants, can_manage }: Props) {
    const view = useSearchableTable(restaurants, {
        'Nama Restoran':r=>r.restaurant_name,'Harga/Paket':r=>Number(r.price_per_packet),Pajak:r=>Number(r.tax_percentage),
        Status:r=>r.is_active?'Aktif':'Nonaktif',Dibuat:r=>r.created_at,
    }, 'Cari restoran atau status', undefined, {key:'Nama Restoran',descending:false});
    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<number | null>(null);
    const form = useForm({ ...empty });
    const { status, errors } = usePage<{ status?: string; errors?: Record<string, string> }>().props;

    function edit(item?: Restaurant) {
        setEditing(item?.id ?? null);
        form.clearErrors();
        form.setData(item ? {
            restaurant_name: item.restaurant_name, price_per_packet: item.price_per_packet,
            tax_percentage: item.tax_percentage, is_active: item.is_active,
        } : { ...empty });
        setOpen(true);
    }
    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.post(editing === null ? '/dashboard/restaurant-settings' : `/dashboard/restaurant-settings/${editing}/update`, {
            preserveScroll: true, onSuccess: () => setOpen(false),
        });
    }
    return <>
        <Head title="Restaurant Settings" />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="flex flex-wrap items-end justify-between gap-3">
                    <div className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm"><Utensils className="size-4" /> <HospitalName /> Hospital</p>
                        <h1 className="text-2xl font-semibold tracking-tight">Restaurant Settings</h1>
                        <p className="text-muted-foreground text-sm">Kelola restoran, harga per paket, dan pajak konsumsi.</p>
                    </div>
                    {can_manage && <Button onClick={() => edit()}><Plus className="size-4" /> Tambah Restoran</Button>}
                </header>
                {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                {errors && Object.values(errors).map((message, i) => <p key={i} role="alert" className="text-destructive text-sm">{message}</p>)}
                <Card>
                    <div className="border-b px-4 pb-4 sm:px-6"><h2 className="font-semibold">Restaurant List</h2></div>
                    <CardContent className="pt-4">
                        {view.controls}
                        <div className="min-w-0 rounded-xl border">
                            <Table className="w-full text-left text-sm">
                                <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                    {['#', 'Nama Restoran', 'Harga/Paket', 'Pajak', 'Status', 'Dibuat', 'Aksi'].map(view.heading)}
                                </TableRow></TableHeader>
                                <TableBody className="divide-y">
                                    {view.total === 0 ? <TableRow><TableCell colSpan={7} className="text-muted-foreground px-4 py-8 text-center">Belum ada restoran.</TableCell></TableRow> :
                                        view.rows.map((item, index) => <TableRow key={item.id} className="hover:bg-muted/40">
                                            <TableCell className="px-4 py-3">{view.offset + index + 1}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3 font-medium">{item.restaurant_name}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">${Number(item.price_per_packet).toLocaleString('en-US')}</TableCell>
                                            <TableCell className="px-4 py-3">{Number(item.tax_percentage)}%</TableCell>
                                            <TableCell className="px-4 py-3"><Badge variant={item.is_active ? 'secondary' : 'outline'}>{item.is_active ? 'Aktif' : 'Nonaktif'}</Badge></TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.created_at}</TableCell>
                                            <TableCell className="px-4 py-3">{can_manage && <div className="flex flex-wrap gap-2">
                                                <Button variant="outline" size="sm" onClick={() => edit(item)}><Pencil className="size-3.5" /> Edit</Button>
                                                <Button variant="outline" size="sm" onClick={() => {
                                                    if (confirm('Perbarui status restoran ini?')) router.post(`/dashboard/restaurant-settings/${item.id}/toggle`, {active: !item.is_active});
                                                }}>{item.is_active ? 'Nonaktifkan' : 'Aktifkan'}</Button>
                                                <Button variant="destructive" size="sm" onClick={() => {
                                                    if (confirm('Hapus restoran ini?')) router.post(`/dashboard/restaurant-settings/${item.id}/delete`);
                                                }}><Trash2 className="size-3.5" /> Hapus</Button>
                                            </div>}</TableCell>
                                        </TableRow>)}
                                </TableBody>
                            </Table>
                        </div>
                    </CardContent>
                </Card>
            </main>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent>
                    <DialogHeader><DialogTitle>{editing === null ? 'Add Restaurant' : 'Edit Restaurant'}</DialogTitle>
                        <DialogDescription>Atur nama, harga paket, dan persentase pajak.</DialogDescription></DialogHeader>
                    <form className="space-y-4" onSubmit={submit}>
                        {([
                            ['restaurant_name', 'Nama Restoran', 'text'],
                            ['price_per_packet', 'Harga per Paket', 'number'],
                            ['tax_percentage', 'Pajak (%)', 'number'],
                        ] as const).map(([key, label, type]) => <label key={key} className="grid gap-1.5 text-sm font-medium">{label}
                            <Input type={type} min={type === 'number' ? 0 : undefined} step={type === 'number' ? '0.01' : undefined}
                                required value={form.data[key]} onChange={(e) => form.setData(key, e.target.value)} />
                            {form.errors[key] && <span className="text-destructive">{form.errors[key]}</span>}
                        </label>)}
                        <label className="flex items-center gap-2 text-sm"><Checkbox  checked={form.data.is_active}
                            onCheckedChange={(e) => form.setData('is_active', e)} /> Aktif</label>
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button>
                            <Button type="submit" disabled={form.processing}>Simpan</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </AppShell>
    </>;
}
