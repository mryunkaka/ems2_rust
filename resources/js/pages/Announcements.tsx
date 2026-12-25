import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Announcement = { id: number; title: string; message: string; target_type: string; scope: string | null;
    target_id: number | null; target_name: string | null; frequency: string; active: boolean; creator: string | null; views: number };
type User = { id: number; name: string };
type Form = { title: string; message: string; target_type: string; scope: string | null; target_id: number | null; frequency: string };
const empty: Form = { title: '', message: '', target_type: 'scope', scope: 'All Divisi', target_id: null, frequency: 'once' };
const frequencies: Record<string,string> = { once: '1x tampil', every_login: 'Setiap login', every_visit: 'Setiap kunjungan' };
const selectClass = 'border-border bg-background rounded-lg border p-2';

export default function Announcements({ announcements, users, scopes, can_broadcast }: { announcements: Announcement[]; users: User[]; scopes: string[]; can_broadcast: boolean }) {
    const [open, setOpen] = useState(false);
    const [broadcast, setBroadcast] = useState(false);
    const [sending, setSending] = useState(false);
    const [deleting, setDeleting] = useState<Announcement | null>(null);
    const [search, setSearch] = useState('');
    const form = useForm<Form>(empty);
    const action = useForm({});
    const { status } = usePage<{ status?: string }>().props;
    const list=useSearchableTable(announcements,{
        Judul:a=>a.title,Target:a=>a.target_type==='user'?a.target_name:a.scope,
        Frekuensi:a=>frequencies[a.frequency],Dilihat:a=>a.views,Status:a=>a.active?'Aktif':'Nonaktif',
    },'Cari judul, isi, penerima, atau pembuat',a=>[a.message,a.creator]);
    function start() {
        setSearch('');form.clearErrors();
        form.setData({ ...empty, scope: scopes[0] ?? null });
        setOpen(true);
    }
    function sendBroadcast() {
        router.post('/dashboard/announcement_manage_action.php', { action: 'quick_broadcast_update' }, {
            onStart: () => setSending(true),
            onSuccess: () => setBroadcast(false),
            onFinish: () => setSending(false),
        });
    }
    return <><Head title="Announcements" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Announcements</h1><p className="text-muted-foreground text-sm">Buat pengumuman untuk pengguna atau divisi tertentu.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="flex flex-wrap items-center gap-3"><h2 className="font-semibold">Aksi Cepat</h2>
            {can_broadcast && <Button variant="outline" onClick={() => setBroadcast(true)}>Broadcast: Ada Update Baru</Button>}</CardContent></Card>
        <Card><CardContent className="space-y-4"><div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="font-semibold">Daftar Pengumuman</h2><Button onClick={() => start()}>Buat Pengumuman</Button></div>
            {list.controls}{list.sortControls}
            {list.rows.map(a => <div key={a.id} className="border-border space-y-2 rounded-xl border p-4"><p className="font-semibold">{a.title}</p>
                <p className="whitespace-pre-line text-sm">{a.message}</p><p className="text-muted-foreground text-sm">
                    {a.target_type === 'user' ? a.target_name : a.scope} · {frequencies[a.frequency]} · {a.creator ?? '—'} · {a.views} user · {a.active ? 'Aktif' : 'Nonaktif'}</p>
                <div className="flex gap-2"><Button variant="outline" disabled={action.processing} onClick={() => action.post('/dashboard/announcements/' + a.id + '/toggle')}>{a.active ? 'Nonaktifkan' : 'Aktifkan'}</Button>
                    <Button variant="ghost" onClick={() => setDeleting(a)}>Hapus</Button></div></div>)}
            {!list.total && <p className="text-muted-foreground">Tidak ada pengumuman yang sesuai.</p>}</CardContent></Card>
        <Dialog open={broadcast} onOpenChange={setBroadcast}><DialogContent><DialogHeader>
            <DialogTitle>Broadcast: Ada Update Baru</DialogTitle>
            <DialogDescription>Kirim pemberitahuan pembaruan ke semua pengguna pada unit ini?</DialogDescription>
        </DialogHeader><DialogFooter>
            <Button variant="outline" disabled={sending} onClick={() => setBroadcast(false)}>Batal</Button>
            <Button disabled={sending} onClick={sendBroadcast}>Kirim Broadcast</Button>
        </DialogFooter></DialogContent></Dialog>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent className="max-h-[90dvh] overflow-y-auto"><DialogHeader><DialogTitle>Buat Pengumuman</DialogTitle>
            <DialogDescription>Pilih penerima dan frekuensi tampil.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post('/dashboard/announcements', { onSuccess: () => setOpen(false) }); }}>
                <label className="grid gap-1 text-sm">Judul<Input required maxLength={255} value={form.data.title} onChange={e => form.setData('title',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Pesan<Textarea rows={4} maxLength={10000} required value={form.data.message} onChange={e => form.setData('message',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Target<FormSelect className={nativeSelectClass(selectClass)} value={form.data.target_type} onValueChange={selectedValue => form.setData('target_type',selectedValue)}>
                    <option value="scope">Divisi</option><option value="user">Pengguna</option></FormSelect></label>
                {form.data.target_type === 'scope' ? <label className="grid gap-1 text-sm">Divisi<FormSelect className={nativeSelectClass(selectClass)} value={form.data.scope ?? ''} onValueChange={selectedValue => form.setData('scope',selectedValue)}>
                    {scopes.map(s => <option key={s}>{s}</option>)}</FormSelect></label> :
                    <><Input type="search" placeholder="Cari nama penerima" aria-label="Cari nama penerima" value={search}
                        onChange={e=>{setSearch(e.target.value);form.setData('target_id',null);}} />
                    <label className="grid gap-1 text-sm">Pengguna<FormSelect required className={nativeSelectClass(selectClass)} value={form.data.target_id ?? ''} onValueChange={selectedValue => form.setData('target_id',Number(selectedValue))}>
                        <option value="">Pilih pengguna</option>{users.filter(u=>u.name.toLowerCase().includes(search.trim().toLowerCase())).map(u => <option key={u.id} value={u.id}>{u.name}</option>)}</FormSelect></label></>}
                <label className="grid gap-1 text-sm">Frekuensi<FormSelect className={nativeSelectClass(selectClass)} value={form.data.frequency} onValueChange={selectedValue => form.setData('frequency',selectedValue)}>
                    {Object.entries(frequencies).map(([k,v]) => <option key={k} value={k}>{v}</option>)}</FormSelect></label>
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{e}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing || (form.data.target_type==='user' && !form.data.target_id)}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!deleting} onOpenChange={v => { if (!v) setDeleting(null); }}><DialogContent><DialogHeader><DialogTitle>Hapus pengumuman?</DialogTitle>
            <DialogDescription>{deleting?.title}</DialogDescription></DialogHeader><Button variant="destructive" disabled={action.processing}
                onClick={() => { if (deleting) action.post('/dashboard/announcements/' + deleting.id + '/delete', { onSuccess: () => setDeleting(null) }); }}>Hapus</Button>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
