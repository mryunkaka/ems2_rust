import { HospitalName } from '@/components/hospital';
import { useSearchableTable } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Ban, Pencil, Plus } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Entry = { id: number; citizen_id: string; unit: string; note: string | null; active: boolean; created_at: string; updated_at: string };
type Props = { entries: Entry[]; can_manage: boolean };

export default function ConsumerBlacklist({ entries, can_manage }: Props) {
    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<number | null>(null);
    const [changing, setChanging] = useState<Entry | null>(null);
    const form = useForm({ citizen_id: '', note: '' });
    const { status } = usePage<{ status?: string }>().props;
    const list=useSearchableTable(entries,{
        'Citizen ID':e=>e.citizen_id,'Unit Input':e=>e.unit,Note:e=>e.note,
        Status:e=>e.active?'Aktif':'Nonaktif',Dibuat:e=>e.created_at,Diubah:e=>e.updated_at,
    },'Cari Citizen ID, unit, status, atau catatan');
    const existing=entries.find(e=>e.citizen_id.toUpperCase()===form.data.citizen_id && e.id!==editing);
    function edit(entry?: Entry) {
        setEditing(entry?.id ?? null);
        form.clearErrors();
        form.setData({ citizen_id: entry?.citizen_id ?? '', note: entry?.note ?? '' });
        setOpen(true);
    }
    function save(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.post(editing === null ? '/dashboard/consumer-blacklist' : `/dashboard/consumer-blacklist/${editing}/update`, {
            preserveScroll: true, onSuccess: () => setOpen(false),
        });
    }
    function changeState() {
        if (!changing) return;
        router.post(`/dashboard/consumer-blacklist/${changing.id}/state`, { active: !changing.active }, {
            preserveScroll: true, onSuccess: () => setChanging(null),
        });
    }
    return <>
        <Head title="Consumer Blacklist" />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="flex flex-wrap items-end justify-between gap-3">
                    <div className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm"><Ban className="size-4" /> <HospitalName /> Hospital</p>
                        <h1 className="text-2xl font-semibold tracking-tight">Consumer Blacklist</h1>
                        <p className="text-muted-foreground text-sm">Blacklist Citizen ID berlaku untuk transaksi farmasi di seluruh unit.</p>
                    </div>
                    {can_manage && <Button onClick={() => edit()}><Plus className="size-4" /> Tambah Blacklist</Button>}
                </header>
                {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                <Card>
                    <div className="flex flex-wrap items-center justify-between gap-3 border-b px-4 pb-4 sm:px-6">
                        <h2 className="font-semibold">Blacklist List</h2>
                    </div>
                    <CardContent className="pt-4">
                        {list.controls}
                        <div className="min-w-0 rounded-xl border">
                            <Table className="w-full text-left text-sm">
                                <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                    {['Citizen ID', 'Unit Input', 'Note', 'Status', 'Dibuat', 'Diubah', 'Aksi'].map(list.heading)}
                                </TableRow></TableHeader>
                                <TableBody className="divide-y">
                                    {list.total === 0 ? <TableRow><TableCell colSpan={7} className="text-muted-foreground px-4 py-8 text-center">Tidak ada blacklist ditemukan.</TableCell></TableRow> :
                                        list.rows.map((entry) => <TableRow key={entry.id}>
                                            <TableCell className="whitespace-nowrap px-4 py-3 font-medium">{entry.citizen_id}</TableCell>
                                            <TableCell className="px-4 py-3">{entry.unit}</TableCell><TableCell className="px-4 py-3">{entry.note || '—'}</TableCell>
                                            <TableCell className="px-4 py-3"><Badge variant={entry.active ? 'secondary' : 'outline'}>{entry.active ? 'Aktif' : 'Nonaktif'}</Badge></TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{entry.created_at}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{entry.updated_at}</TableCell>
                                            <TableCell className="px-4 py-3">{can_manage && <div className="flex gap-2">
                                                <Button variant="outline" size="sm" onClick={() => edit(entry)}><Pencil className="size-3.5" /> Edit</Button>
                                                <Button variant="outline" size="sm" onClick={() => setChanging(entry)}>{entry.active ? 'Nonaktifkan' : 'Aktifkan'}</Button>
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
                    <DialogHeader><DialogTitle>{editing === null ? 'Add Consumer Blacklist' : 'Edit Consumer Blacklist'}</DialogTitle>
                        <DialogDescription>Masukkan Citizen ID dan catatan pemblokiran.</DialogDescription></DialogHeader>
                    <form className="space-y-4" onSubmit={save}>
                        <label className="grid gap-1.5 text-sm font-medium">Citizen ID
                            <Input required minLength={6} maxLength={255} pattern="(?=.*[A-Z])[A-Z0-9]{6,20}" title="6–20 huruf atau angka dengan minimal satu huruf" autoCapitalize="characters" value={form.data.citizen_id} onChange={(e) => form.setData('citizen_id', e.target.value.toUpperCase().replace(/[^A-Z0-9]/g,''))} />
                            <span className="text-xs text-muted-foreground">6–20 karakter, minimal satu huruf. Spasi dan tanda baca dihapus.</span>
                            {existing && <span role="status">{editing===null ? 'ID ini sudah terdaftar. Menyimpan akan mengaktifkan blacklist dan mengganti unit serta catatan sebelumnya.' : 'ID ini sudah digunakan entri lain.'}</span>}
                            {form.errors.citizen_id && <span className="text-destructive">{form.errors.citizen_id}</span>}
                        </label>
                        <label className="grid gap-1.5 text-sm font-medium">Catatan
                            <Textarea maxLength={1000} value={form.data.note} onChange={(e) => form.setData('note', e.target.value)} />
                            {form.errors.note && <span className="text-destructive">{form.errors.note}</span>}
                        </label>
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setOpen(false)}>Batal</Button>
                            <Button type="submit" disabled={form.processing || (editing!==null && !!existing)}>{existing && editing===null ? 'Perbarui dan aktifkan' : 'Simpan'}</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
            <Dialog open={!!changing} onOpenChange={(value) => { if (!value) setChanging(null); }}>
                <DialogContent>
                    <DialogHeader><DialogTitle>Ubah Status Blacklist</DialogTitle>
                        <DialogDescription>Ubah status untuk {changing?.citizen_id}?</DialogDescription></DialogHeader>
                    <DialogFooter><Button variant="outline" onClick={() => setChanging(null)}>Batal</Button>
                        <Button onClick={changeState}>Konfirmasi</Button></DialogFooter>
                </DialogContent>
            </Dialog>
        </AppShell>
    </>;
}
