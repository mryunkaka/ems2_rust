import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { PageSizeSelect } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { Pencil, Plus, Trash2, Users } from 'lucide-react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { eventDate } from '@/lib/event-date';

type Event = { id: number; name: string; date: string; location: string | null; description: string | null; active: boolean; participants: number };
type Form = { name: string; date: string; location: string; description: string; active: boolean };
const empty: Form = { name: '', date: '', location: '', description: '', active: true };

export default function EventManagement({ events }: { events: Event[] }) {
    const [search, setSearch] = useState('');
    const [page, setPage] = useState(0);
    const [pageSize, setPageSize] = useState(10);
    const [sort, setSort] = useState<{ key: 'name' | 'date' | 'location' | 'active' | 'participants'; descending: boolean } | null>(null);
    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<Event | null>(null);
    const [deleting, setDeleting] = useState<Event | null>(null);
    const form = useForm<Form>(empty);
    const remove = useForm({});
    const { status } = usePage<{ status?: string }>().props;
    const rows = events.filter(e => [e.name, e.location, e.description, e.date, e.active ? 'aktif' : 'nonaktif', e.participants].join(' ').toLowerCase().includes(search.trim().toLowerCase()));
    if (sort) rows.sort((a, b) => {
        const left = a[sort.key] ?? '';
        const right = b[sort.key] ?? '';
        const comparison = typeof left === 'number' && typeof right === 'number'
            ? left - right : String(left).localeCompare(String(right), 'id', { numeric: true });
        return sort.descending ? -comparison : comparison;
    });
    const pageCount = Math.max(1, Math.ceil(rows.length / pageSize));
    const currentPage = Math.min(page, pageCount - 1);
    const columns = [
        { label: 'Nama Event', key: 'name' }, { label: 'Tanggal', key: 'date' },
        { label: 'Lokasi', key: 'location' }, { label: 'Status', key: 'active' },
        { label: 'Peserta', key: 'participants' },
    ] as const;
    function edit(event?: Event) {
        setEditing(event ?? null);
        form.clearErrors();
        form.setData(event ? { name: event.name, date: event.date, location: event.location ?? '', description: event.description ?? '', active: event.active } : empty);
        setOpen(true);
    }
    return <><Head title="Event Management" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-end justify-between gap-3"><div><h1 className="text-2xl font-semibold">Event Management</h1>
            <p className="text-muted-foreground text-sm">Tambah, edit, dan kelola event beserta peserta.</p></div>
            <Button onClick={() => edit()}><Plus className="size-4" /> Tambah Event</Button></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Daftar Event</h2>
            <div className="flex flex-wrap items-center justify-between gap-3">
                <label className="flex items-center gap-2 text-sm">Tampilkan
                    <PageSizeSelect value={pageSize} onChange={next => { setPageSize(next); setPage(0); }} /> data
                </label>
                <Input className="w-full sm:w-64" placeholder="Cari event atau lokasi" value={search}
                    onChange={e => { setSearch(e.target.value); setPage(0); }} />
            </div>
            <div className="min-w-0 rounded-xl border"><Table className="w-full text-left text-sm">
                <TableHeader className="bg-muted"><TableRow><TableHead className="p-3">#</TableHead>{columns.map(({ label, key }) =>
                    <TableHead key={key} className="whitespace-nowrap p-3" aria-sort={sort?.key === key ? sort.descending ? 'descending' : 'ascending' : 'none'}>
                        <Button variant="ghost" className="h-auto p-0" type="button" onClick={() => { setSort({ key, descending: sort?.key === key ? !sort.descending : false }); setPage(0); }}>
                            {label} <span aria-hidden="true">{sort?.key === key ? sort.descending ? <SortArrowDown aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUp aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</span>
                        </Button>
                    </TableHead>)}<TableHead className="p-3">Aksi</TableHead></TableRow></TableHeader>
                <TableBody className="divide-y">{rows.slice(currentPage * pageSize, (currentPage + 1) * pageSize).map((e, index) =>
                    <TableRow key={e.id}><TableCell className="p-3">{currentPage * pageSize + index + 1}</TableCell>
                    <TableCell className="min-w-36 p-3 font-medium"><Link className="text-primary hover:underline" href={`/dashboard/events/${e.id}/participants`}>{e.name}</Link></TableCell>
                    <TableCell className="whitespace-nowrap p-3">{eventDate(e.date)}</TableCell><TableCell className="min-w-44 p-3">{e.location || '—'}</TableCell>
                    <TableCell className="p-3"><span className={e.active ? 'text-emerald-700 dark:text-emerald-400' : 'text-muted-foreground'}>{e.active ? 'Aktif' : 'Nonaktif'}</span></TableCell><TableCell className="p-3">{e.participants}</TableCell>
                    <TableCell className="whitespace-nowrap p-3"><Link className={buttonVariants({ variant: 'outline' })} href={`/dashboard/events/${e.id}/participants`}><Users className="size-4" /> Peserta</Link>
                        <Button variant="ghost" onClick={() => edit(e)} aria-label="Edit event"><Pencil className="size-4" /></Button>
                        <Button variant="ghost" onClick={() => setDeleting(e)} aria-label="Hapus event"><Trash2 className="size-4" /></Button></TableCell></TableRow>)}</TableBody>
            </Table>{!rows.length && <p className="text-muted-foreground p-4">Belum ada event yang sesuai.</p>}</div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
                <span className="text-muted-foreground">{rows.length} event · Halaman {currentPage + 1} dari {pageCount}</span>
                <div className="flex gap-2">
                    <Button variant="outline" disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>Sebelumnya</Button>
                    <Button variant="outline" disabled={currentPage + 1 >= pageCount} onClick={() => setPage(currentPage + 1)}>Berikutnya</Button>
                </div>
            </div>
        </CardContent></Card>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent><DialogHeader><DialogTitle>{editing ? 'Edit Event' : 'Tambah Event'}</DialogTitle>
            <DialogDescription>Isi informasi event.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post(editing ? `/dashboard/events/${editing.id}/update` : '/dashboard/events', { onSuccess: () => setOpen(false) }); }}>
                <label className="grid gap-1 text-sm">Nama Event<Input required maxLength={200} value={form.data.name} onChange={e => form.setData('name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tanggal Event<Input required type="date" value={form.data.date} onChange={e => form.setData('date',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Lokasi<Input maxLength={500} value={form.data.location} onChange={e => form.setData('location',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Keterangan<Textarea maxLength={5000} value={form.data.description} onChange={e => form.setData('description',e.target.value)} /></label>
                <label className="flex gap-2 text-sm"><Checkbox  checked={form.data.active} onCheckedChange={e => form.setData('active',e)} /> Event Aktif</label>
                {Object.values(form.errors).map((error,i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!deleting} onOpenChange={v => { if (!v) setDeleting(null); }}><DialogContent><DialogHeader><DialogTitle>Hapus event?</DialogTitle>
            <DialogDescription>{deleting?.name}, peserta, kelompok, dan riwayat pendaftarannya akan dihapus permanen.</DialogDescription></DialogHeader>
            <Button variant="destructive" disabled={remove.processing} onClick={() => { if (deleting) remove.post(`/dashboard/events/${deleting.id}/delete`, { onSuccess: () => setDeleting(null) }); }}>Hapus</Button>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
