import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { useSearchableTable } from '@/components/table-pagination';
import { PageSizeSelect } from '@/components/table-pagination';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Participant = { name: string; position: string | null; batch: number | null; gender: string | null;
    citizen_id: string | null; phone: string | null; registered: string | null; reason: string | null };
type Group = { id: number; name: string; members: Pick<Participant, 'name' | 'position' | 'gender' | 'batch'>[] };
type Cancelled = Pick<Participant, 'name' | 'position' | 'batch' | 'reason'> & { cancelled:string };
const positions: Record<string, string> = {
    trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Asst',
    general_practitioner: 'Dokter Umum', specialist: 'Dokter Spesialis',
};
const months = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];
function registrationDate(value: string | null) {
    const match = value?.match(/^(\d{4})-(\d{2})-(\d{2}) (\d{2}:\d{2})/);
    if (!match) return value ?? '—';
    return `${match[3]} ${months[Number(match[2]) - 1]} ${match[1]} ${match[4]}`;
}
export default function EventParticipants({ id, name, participants, cancelled, groups }: { id: number; name: string; participants: Participant[]; cancelled:Cancelled[]; groups: Group[] }) {
    const [search, setSearch] = useState('');
    const [page, setPage] = useState(0);
    const [pageSize, setPageSize] = useState(10);
    const [sort, setSort] = useState<{ key: keyof Participant; descending: boolean }>({ key: 'registered', descending: true });
    const form = useForm({ size: 4, male: 0, female: 0, replace: false });
    const { status } = usePage<{ status?: string }>().props;
    const overCapacity=form.data.male + form.data.female > form.data.size;
    const cancellations=useSearchableTable(cancelled,{
        Nama:p=>p.name,Jabatan:p=>positions[p.position ?? ''] ?? p.position,Batch:p=>p.batch,
        'Waktu Batal':p=>p.cancelled,Alasan:p=>p.reason,
    },'Cari peserta atau alasan pembatalan',p=>[registrationDate(p.cancelled)],{key:'Waktu Batal',descending:true});
    function exportGroups() {
        const lines = ['EVENT: ' + name, '==============================', ''];
        for (const group of groups) {
            if (!group.members.length) continue;
            const women = group.members.filter(m => m.gender?.toLowerCase() === 'perempuan');
            const others = group.members.filter(m => m.gender?.toLowerCase() !== 'perempuan');
            lines.push(group.name.toUpperCase(), ...[...women, ...others].map((m, i) => `${i + 1}. ${m.name}`), '');
        }
        const now = new Date();
        const pad = (value: number) => String(value).padStart(2, '0');
        const timestamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}_${pad(now.getHours())}-${pad(now.getMinutes())}-${pad(now.getSeconds())}`;
        const safeName = name.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '') || 'event';
        const url = URL.createObjectURL(new Blob([lines.join('\n')], { type: 'text/plain;charset=utf-8' }));
        const link = document.createElement('a'); link.href = url; link.download = `kelompok_${safeName}_${timestamp}.txt`; link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
    }
    const columns: { label: string; key: keyof Participant }[] = [
        { label: 'Nama', key: 'name' }, { label: 'Jabatan', key: 'position' },
        { label: 'Batch', key: 'batch' }, { label: 'Jenis Kelamin', key: 'gender' },
        { label: 'Citizen ID', key: 'citizen_id' }, { label: 'No HP IC', key: 'phone' },
        { label: 'Waktu Daftar', key: 'registered' }, { label: 'Alasan Daftar Ulang', key: 'reason' },
    ];
    const rows = participants.filter(p => columns.some(({ key }) =>
        [p[key],key==='position' ? positions[p.position ?? ''] : '',key==='registered' ? registrationDate(p.registered) : ''].join(' ').toLowerCase().includes(search.trim().toLowerCase())))
        .sort((a, b) => {
            const av = a[sort.key] ?? ''; const bv = b[sort.key] ?? '';
            const comparison = String(av).localeCompare(String(bv), 'id', { numeric: true });
            return sort.descending ? -comparison : comparison;
        });
    const pageCount = Math.max(1, Math.ceil(rows.length / pageSize));
    const currentPage = Math.min(page, pageCount - 1);
    const visibleRows = rows.slice(currentPage * pageSize, (currentPage + 1) * pageSize);
    return <><Head title="Event Participants" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-end justify-between gap-3"><div><h1 className="text-2xl font-semibold">Event Participants</h1>
            <p className="text-muted-foreground text-sm">{name}</p></div><a className={buttonVariants({ variant: 'outline' })} href="/dashboard/events">Kembali</a></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Daftar Peserta · {participants.length} orang</h2>
            <div className="flex flex-wrap items-center justify-between gap-3">
                <label className="flex items-center gap-2 text-sm">Tampilkan
                    <PageSizeSelect value={pageSize} onChange={next => { setPageSize(next); setPage(0); }} /> data
                </label>
                <Input className="w-full sm:w-64" placeholder="Cari peserta" value={search}
                    onChange={e => { setSearch(e.target.value); setPage(0); }} />
            </div>
            <div className="min-w-0 rounded-xl border"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                <TableHead className="p-3">#</TableHead>{columns.map(({ label, key }) => <TableHead key={key} className="whitespace-nowrap p-3"
                    aria-sort={sort.key === key ? (sort.descending ? 'descending' : 'ascending') : 'none'}>
                    <Button variant="ghost" className="h-auto p-0" type="button" onClick={() => { setSort({ key, descending: sort.key === key ? !sort.descending : false }); setPage(0); }}>
                        {label} <span aria-hidden="true">{sort.key === key ? (sort.descending ? <SortArrowDown aria-hidden className="size-3.5 opacity-70" /> : <SortArrowUp aria-hidden className="size-3.5 opacity-70" />) : <SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</span>
                    </Button></TableHead>)}</TableRow></TableHeader>
                <TableBody className="divide-y">{visibleRows.map((p,i) => <TableRow key={i}>{[currentPage * pageSize + i + 1,p.name,positions[p.position ?? ''] ?? p.position,p.batch,p.gender,p.citizen_id,p.phone,registrationDate(p.registered),p.reason].map((v,n) =>
                    <TableCell key={n} className="whitespace-nowrap p-3">{v ?? '—'}</TableCell>)}</TableRow>)}</TableBody></Table>
                {!rows.length && <p className="text-muted-foreground p-4">Tidak ada peserta.</p>}</div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
                <span className="text-muted-foreground">{rows.length} peserta · Halaman {currentPage + 1} dari {pageCount}</span>
                <div className="flex gap-2">
                    <Button variant="outline" disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>Sebelumnya</Button>
                    <Button variant="outline" disabled={currentPage + 1 >= pageCount} onClick={() => setPage(currentPage + 1)}>Berikutnya</Button>
                </div>
            </div>
        </CardContent></Card>
        {cancelled.length > 0 && <Card><CardContent className="space-y-3"><h2 className="font-semibold">Peserta yang Membatalkan · {cancelled.length} orang</h2>{cancellations.controls}
            <div className="min-w-0 rounded-xl border"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                {['#','Nama','Jabatan','Batch','Waktu Batal','Alasan'].map(cancellations.heading)}</TableRow></TableHeader>
                <TableBody className="divide-y">{cancellations.rows.map((p,i) => <TableRow key={i}>{[cancellations.offset+i+1,p.name,positions[p.position ?? ''] ?? p.position,p.batch,registrationDate(p.cancelled),p.reason].map((v,n) =>
                    <TableCell key={n} className="whitespace-nowrap p-3">{v ?? '—'}</TableCell>)}</TableRow>)}</TableBody></Table>
                {!cancellations.total && <p className="text-muted-foreground p-4">Tidak ada pembatalan yang sesuai.</p>}</div>
        </CardContent></Card>}
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Generate Kelompok</h2>
            <p className="text-muted-foreground text-sm">Pastikan daftar peserta sudah final sebelum membuat kelompok.</p>
            <p className="text-sm" aria-live="polite">{participants.filter(p=>p.gender==='Laki-laki').length} laki-laki · {participants.filter(p=>p.gender==='Perempuan').length} perempuan · {form.data.size>=2 ? Math.ceil(participants.length/form.data.size) : '—'} kelompok</p>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (overCapacity) return; form.post('/dashboard/events/' + id + '/groups', { preserveScroll: true, onSuccess: () => form.setData('replace', false) }); }}>
                <label className="grid max-w-sm gap-1 text-sm">Jumlah Orang / Kelompok
                    <Input type="number" required min={2} value={form.data.size} onChange={e => form.setData('size', Number(e.target.value))} />
                </label>
                {(['male', 'female'] as const).map(key => <fieldset key={key} className="space-y-2">
                    <legend className="mb-2 text-sm font-medium">{key === 'male' ? 'Laki-laki / Kelompok' : 'Perempuan / Kelompok'}</legend>
                    <div className="flex flex-wrap gap-2">{Array.from({ length: 11 }, (_, n) => <label key={n} className="cursor-pointer">
                        <input className="peer sr-only" type="radio" name={key} value={n} checked={form.data[key] === n}
                            onChange={() => form.setData(key, n)} />
                        <span className={buttonVariants({ variant: form.data[key] === n ? 'default' : 'outline', size: 'sm' }) + ' peer-focus-visible:ring-ring peer-focus-visible:ring-2'}>{n}</span>
                    </label>)}</div>
                </fieldset>)}
                {overCapacity && <p role="alert" className="text-destructive text-sm">Jumlah laki-laki dan perempuan melebihi kapasitas kelompok.</p>}
                {groups.length > 0 && <label className="flex gap-2 text-sm"><Checkbox  required checked={form.data.replace} onCheckedChange={e => form.setData('replace',e)} /> Ganti kelompok yang sudah ada</label>}
                {Object.values(form.errors).map((error,n) => <p key={n} role="alert" className="text-destructive text-sm">{error}</p>)}
                <Button type="submit" disabled={form.processing || overCapacity || !participants.length}>Generate Kelompok</Button>
            </form>
            {groups.length > 0 && <Button variant="outline" onClick={exportGroups}>Export Kelompok</Button>}
        </CardContent></Card>
        {groups.map(g => <Card key={g.id}><CardContent className="space-y-3">
            <h2 className="font-semibold">{g.name}</h2>
            <div className="min-w-0 rounded-xl border"><Table className="w-full text-left text-sm">
                <TableHeader className="bg-muted"><TableRow>{['#','Nama','Jabatan','Gender','Batch'].map(c => <TableHead key={c} className="whitespace-nowrap p-3">{c}</TableHead>)}</TableRow></TableHeader>
                <TableBody className="divide-y">{g.members.map((m,i) => <TableRow key={i}>
                    {[i+1,m.name,positions[m.position ?? ''] ?? m.position,m.gender,m.batch].map((v,n) => <TableCell key={n} className="whitespace-nowrap p-3">{v ?? '—'}</TableCell>)}
                </TableRow>)}</TableBody>
            </Table></div>
        </CardContent></Card>)}
    </main></AppShell></>;
}
