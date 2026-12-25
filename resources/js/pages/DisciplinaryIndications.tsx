import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, useForm, usePage } from '@inertiajs/react';
import { Pencil, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogDescription } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Indication = { id: number; code: string; name: string; description: string | null; points: number;
    tolerance: string; active: boolean; created_by: string | null; updated_by: string | null; updated: string | null };
type Form = { name: string; description: string; points: number; tolerance: string; active: boolean };
const empty: Form = { name: '', description: '', points: 0, tolerance: 'tolerable', active: true };

export default function DisciplinaryIndications({ indications }: { indications: Indication[] }) {
    const view=useSearchableTable(indications,{
        'Kategori / Pelanggaran':i=>i.name,Poin:i=>i.points,Toleransi:i=>i.tolerance==='non_tolerable'?'Tidak ditoleransi':'Masih ditoleransi',
        Status:i=>i.active?'Aktif':'Nonaktif',Deskripsi:i=>i.description,Riwayat:i=>i.updated,
    },'Cari kategori, kode, atau toleransi',i=>[i.code,i.created_by,i.updated_by]);
    const [editing, setEditing] = useState<Indication | null>(null);
    const [open, setOpen] = useState(false);
    const [deleting, setDeleting] = useState<Indication | null>(null);
    const form = useForm<Form>(empty);
    const remove = useForm({});
    const { status } = usePage<{ status?: string }>().props;
    function edit(item?: Indication) {
        setEditing(item ?? null);
        form.clearErrors();
        form.setData(item ? { name: item.name, description: item.description ?? '', points: item.points, tolerance: item.tolerance, active: item.active } : empty);
        setOpen(true);
    }
    return <><Head title="Violation Categories" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-end justify-between gap-3"><div><h1 className="text-2xl font-semibold">Violation Categories</h1>
            <p className="text-muted-foreground text-sm">Kelola kategori pelanggaran, bobot poin, dan tingkat toleransi.</p></div>
            <Button onClick={() => edit()}><Plus className="size-4" /> Tambah Poin</Button></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4">{view.controls}
            <div className="min-w-0 rounded-xl border"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                {['Kategori / Pelanggaran','Poin','Toleransi','Status','Deskripsi','Riwayat','Aksi'].map(view.heading)}</TableRow></TableHeader>
                <TableBody className="divide-y">{view.rows.map(i => <TableRow key={i.id}><TableCell className="whitespace-nowrap p-3 font-medium">{i.name}<p className="text-muted-foreground text-xs">{i.code}</p></TableCell>
                    <TableCell className="p-3">{i.points}</TableCell><TableCell className="whitespace-nowrap p-3">{i.tolerance === 'non_tolerable' ? 'Tidak Ditoleransi' : 'Masih Ditoleransi'}</TableCell>
                    <TableCell className="p-3">{i.active ? 'Aktif' : 'Nonaktif'}</TableCell><TableCell className="min-w-64 whitespace-pre-line p-3">{i.description ?? '—'}</TableCell>
                    <TableCell className="min-w-48 p-3">Tambah: {i.created_by ?? '—'}<p className="text-muted-foreground">Update: {i.updated_by ?? '—'} · {i.updated ?? '—'}</p></TableCell>
                    <TableCell className="whitespace-nowrap p-3"><Button variant="outline" onClick={() => edit(i)}><Pencil className="size-4" /> Edit</Button>
                        <Button variant="ghost" onClick={() => setDeleting(i)} aria-label="Hapus"><Trash2 className="size-4" /></Button></TableCell></TableRow>)}</TableBody></Table>
                {!view.total && <p className="text-muted-foreground p-4">Tidak ada data.</p>}</div></CardContent></Card>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent><DialogHeader><DialogTitle>{editing ? 'Edit Poin' : 'Tambah Poin'}</DialogTitle>
            <DialogDescription>Isi data kategori pelanggaran.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post(editing ? `/dashboard/disciplinary-indications/${editing.id}/update` : '/dashboard/disciplinary-indications', { onSuccess: () => setOpen(false) }); }}>
                <label className="grid gap-1 text-sm">Nama<Input required maxLength={150} value={form.data.name} onChange={e => form.setData('name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Poin<Input type="number" min={0} max={10000} required value={form.data.points} onChange={e => form.setData('points',Number(e.target.value))} /></label>
                <label className="grid gap-1 text-sm">Toleransi<FormSelect className={nativeSelectClass()} value={form.data.tolerance} onValueChange={selectedValue => form.setData('tolerance',selectedValue)}>
                    <option value="tolerable">Masih Ditoleransi</option><option value="non_tolerable">Tidak Ditoleransi</option></FormSelect></label>
                <label className="grid gap-1 text-sm">Deskripsi<Textarea value={form.data.description} onChange={e => form.setData('description',e.target.value)} /></label>
                <label className="flex items-center gap-2 text-sm"><Checkbox  checked={form.data.active} onCheckedChange={e => form.setData('active',e)} /> Aktif</label>
                {Object.values(form.errors).map((error,n) => <p key={n} role="alert" className="text-destructive text-sm">{error}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!deleting} onOpenChange={v => { if (!v) setDeleting(null); }}><DialogContent><DialogHeader><DialogTitle>Hapus kategori?</DialogTitle>
            <DialogDescription>{deleting?.name}. Riwayat kasus menyimpan salinan nama dan poin.</DialogDescription></DialogHeader>
            <Button variant="destructive" disabled={remove.processing} onClick={() => { if (deleting) remove.post(`/dashboard/disciplinary-indications/${deleting.id}/delete`, { onSuccess: () => setDeleting(null) }); }}>Hapus</Button>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
