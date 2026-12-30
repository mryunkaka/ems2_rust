import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { FormSelect } from '@/components/form-select';
import { PageSizeSelect } from '@/components/table-pagination';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Salary = { source: boolean; id: number; medic_id: number | null; name: string; position: string | null; start: string; end: string; transactions: number;
    items: number; revenue: number; bonus: number; status: string; paid_by: string | null; paid_at: string | null;
    archive_paid_recorded: boolean };
type Recipient = { id: number; name: string; position: string; batch: number | null };
function salaryStatus(s:Salary) {
    return s.status === 'paid' ? 'Dibayar' : s.status === 'review' ? 'Perlu pemeriksaan' : 'Pending';
}
type Summary = { medics: number; transactions: number; items: number; revenue: number; bonus: number; paid: number };
type Props = { mdt_reviews: { id:number; citizen:string; sold:string; medic:string; reported:string|null; current_name:string|null }[]; salaries: Salary[]; recipients: Recipient[]; range: string; start: string; finish: string; unit: string; can_choose_unit: boolean; summary: Summary | null; can_generate: boolean; can_pay: boolean; can_view_own_pharmacy_salary: boolean };
const ranges = [['week1','3 Minggu Lalu'],['week2','2 Minggu Lalu'],['week3','Minggu Lalu'],['week4','Minggu Ini'],['custom','Custom']];
const money = (n: number) => '$ ' + new Intl.NumberFormat('en-US').format(n);
const periodDate = (date: string) => new Date(date + 'T00:00:00').toLocaleDateString('id-ID', { day: '2-digit', month: 'short', year: 'numeric' });
function duration(seconds: number) { return `${Math.floor(seconds / 3600)} jam ${Math.floor(seconds % 3600 / 60)} mnt`; }

export default function Salaries({ mdt_reviews = [], salaries, recipients, range, start, finish, unit, can_choose_unit, summary, can_generate, can_pay, can_view_own_pharmacy_salary }: Props) {
    const totals = summary ?? { medics: 0, transactions: 0, items: 0, revenue: 0, bonus: 0, paid: 0 };
    const personalView = !can_pay || new URLSearchParams(window.location.search).get('own_pharmacy') === 'true';
    const personalTotals = salaries.reduce((result, salary) => {
        result.all += salary.bonus;
        if (salary.status === 'paid') result.paid += salary.bonus;
        else if (salary.status === 'pending') result.pending += salary.bonus;
        else if (salary.status === 'review') result.review += salary.bonus;
        return result;
    }, { all: 0, paid: 0, pending: 0, review: 0 });
    const [filter, setFilter] = useState(range);
    const [from, setFrom] = useState(start);
    const [to, setTo] = useState(finish);
    const [selected, setSelected] = useState<Salary | null>(null);
    const [generate, setGenerate] = useState(false);
    const [search, setSearch] = useState('');
    const [page, setPage] = useState(0);
    const [pageSize, setPageSize] = useState(10);
    const [sort, setSort] = useState<{ key: 'position' | 'duty' | 'paid_by' | 'start' | 'name' | 'bonus' | 'status'; desc: boolean }>({ key: 'start', desc: true });
    const pay = useForm({ method: 'direct', proxy_user_id: '', source: false, unit });
    const [recipientQuery,setRecipientQuery] = useState('');
    const recipient = recipients.find(r=>String(r.id)===pay.data.proxy_user_id);
    const matches = recipients.filter(r=>r.name.toLowerCase().includes(recipientQuery.trim().toLowerCase()));
    const gen = useForm({});
    const { status } = usePage<{ status?: string }>().props;
    const [duty, setDuty] = useState<Record<string, number> | null>(null);
    const [dutyState, setDutyState] = useState<'loading' | 'ready' | 'error'>('loading');
    const [retry, setRetry] = useState(0);
    useEffect(() => {
        const controller = new AbortController();
        setDutyState('loading');
        setDuty(null);
        const query = new URLSearchParams({ from: start, to: finish, unit });
        fetch('/dashboard/salaries/duty?' + query, { signal: controller.signal, headers: { Accept: 'application/json' } })
            .then(response => { if (!response.ok) throw new Error('Duty unavailable'); return response.json(); })
            .then((data: { success: boolean; seconds?: Record<string, number> }) => {
                if (!data.success || !data.seconds) throw new Error('Duty unavailable');
                if (controller.signal.aborted) return;
                setDuty(data.seconds); setDutyState('ready');
            })
            .catch(() => { if (!controller.signal.aborted) setDutyState('error'); });
        return () => controller.abort();
    }, [start, finish, unit, retry]);
    function dutyLabel(id: number | null) {
        if (dutyState === 'loading') return 'Memuat…';
        const seconds = id === null ? undefined : duty?.[id];
        return seconds === undefined ? 'Tidak tersedia' : duration(seconds);
    }
    const remaining = totals.bonus - totals.paid;
    const percent = totals.bonus ? Math.round(totals.paid / totals.bonus * 100) : 0;
    const filtered = salaries.filter(s => [s.name, s.position, s.start, s.end, s.status, salaryStatus(s), s.paid_by, s.paid_at, s.bonus, money(s.bonus), dutyLabel(s.medic_id)].join(' ').toLowerCase().includes(search.toLowerCase()))
        .sort((a, b) => {
            const field = (row:Salary) => sort.key==='duty' ? duty?.[row.medic_id ?? -1] ?? -1 : row[sort.key] ?? '';
            const x = field(a), y = field(b);
            return (x > y ? 1 : x < y ? -1 : 0) * (sort.desc ? -1 : 1) || b.id - a.id;
        });
    const pages = Math.max(1, Math.ceil(filtered.length / pageSize));
    const currentPage = Math.min(page, pages - 1);
    const visible = filtered.slice(currentPage * pageSize, (currentPage + 1) * pageSize);
    function sortBy(key: typeof sort.key) {
        setSort({ key, desc: sort.key === key ? !sort.desc : true });
        setPage(0);
    }
    return <><Head title="Gaji Mingguan" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold tracking-tight">Gaji Mingguan</h1>
            <p className="text-muted-foreground text-sm">{unit === 'alta' ? 'Alta' : 'Roxwood'} · {personalView ? 'Semua periode' : `${periodDate(start)} – ${periodDate(finish)}`}</p>
            <p className="text-muted-foreground text-sm">Gaji Senin–Minggu diproses otomatis setiap Minggu pukul 23.59 WIB.</p></header>
        <div className="flex flex-wrap items-center gap-2">
            {can_choose_unit && ['roxwood', 'alta'].map(u => <Button key={u} variant={unit === u ? 'default' : 'outline'} onClick={() => router.get('/dashboard/salaries', { unit: u, range, ...(range === 'custom' ? { from: start, to: finish } : {}) })}>{u === 'alta' ? 'Alta' : 'Roxwood'}</Button>)}
            {can_view_own_pharmacy_salary && <Button variant={personalView ? 'default' : 'outline'} onClick={() => router.get('/dashboard/salaries', { unit, range, own_pharmacy: personalView ? undefined : true })}>Gaji Farmasi Saya</Button>}
        </div>
        {status && <p role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-emerald-800">{status}</p>}
        {can_pay && !personalView && <Card><CardContent><h2 className="mb-3 font-semibold">Filter Rentang Tanggal</h2>
            <form className="grid items-end gap-3 sm:grid-cols-2 xl:grid-cols-4" onSubmit={e => { e.preventDefault(); router.get('/dashboard/salaries',
                { unit, range: filter, ...(filter === 'custom' ? { from, to } : {}) }); }}>
                <label className="grid gap-2 text-sm">Rentang<FormSelect className={nativeSelectClass()} value={filter} onValueChange={selectedValue => setFilter(selectedValue)}>
                    {ranges.map(([v,l]) => <option value={v} key={v}>{l}</option>)}</FormSelect></label>
                <label className="grid gap-2 text-sm">Tanggal Awal<Input type="date" required disabled={filter !== 'custom'} value={from} onChange={e => setFrom(e.target.value)} /></label>
                <label className="grid gap-2 text-sm">Tanggal Akhir<Input type="date" required disabled={filter !== 'custom'} min={from} value={to} onChange={e => setTo(e.target.value)} /></label>
                <Button type="submit">Terapkan</Button>
            </form>
        </CardContent></Card>}
        {mdt_reviews.length > 0 && !personalView && <details open className="rounded-xl border border-amber-400 bg-amber-50 p-4 text-sm text-amber-950 dark:bg-amber-950 dark:text-amber-100">
            <summary className="cursor-pointer font-semibold">Periksa Citizen ID sebelum penggajian · {mdt_reviews.length} transaksi</summary>
            <p className="my-2">MDT belum tersedia saat transaksi disimpan. Cocokkan ID dan nama untuk periode {start} – {finish}. Nominal gaji tidak dipotong otomatis.</p>
            <div className="max-h-80 overflow-auto"><table className="w-full whitespace-nowrap text-left">
                <thead><tr>{['Transaksi','Waktu WIB','Petugas','Citizen ID','Nama dari petugas','Profil saat ini'].map(h => <th className="p-2" key={h}>{h}</th>)}</tr></thead>
                <tbody>{mdt_reviews.map(r => <tr key={r.id} className="border-t">
                    <td className="p-2">#{r.id}</td><td className="p-2">{r.sold}</td><td className="p-2">{r.medic}</td>
                    <td className="p-2 font-semibold">{r.citizen}</td><td className="p-2">{r.reported || '—'}</td>
                    <td className="p-2">{r.current_name || 'Belum tersedia'}</td>
                </tr>)}</tbody>
            </table></div>
        </details>}
        {can_pay && !personalView && <><Card><CardContent><h2 className="font-semibold">Ringkasan Gaji</h2>
            <p className="mt-3 text-2xl font-semibold">{money(totals.bonus)}</p><p className="text-muted-foreground text-sm">Total Bonus (40%) · {percent}% dibayarkan</p>
            <div className="bg-muted mt-3 h-2 overflow-hidden rounded-full"><div className="bg-primary h-full" style={{width: percent + '%'}} /></div>
        </CardContent></Card>
        <div className="grid grid-cols-2 gap-3 xl:grid-cols-5">{[['Total Transaksi',totals.transactions],['Total Item',totals.items],
            ['Total Pemasukan',money(totals.revenue)],['Sudah Dibayarkan',money(totals.paid)],['Sisa Bonus',money(remaining)]].map(([l,v]) =>
            <Card key={l}><CardContent><p className="text-muted-foreground text-sm">{l}</p><p className="text-xl font-semibold">{v}</p></CardContent></Card>)}</div>
        </>}
        {personalView && <>
            <p className="text-muted-foreground text-sm">Menampilkan riwayat gaji Anda dari semua periode.</p>
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                {[
                    ['Total Gaji', personalTotals.all],
                    ['Sudah Dibayar', personalTotals.paid],
                    ['Belum Dibayar', personalTotals.pending],
                    ['Perlu Pemeriksaan', personalTotals.review],
                ].map(([label, amount]) => <Card key={String(label)}><CardContent>
                    <p className="text-muted-foreground text-sm">{label}</p>
                    <p className="mt-2 text-xl font-semibold">{money(Number(amount))}</p>
                </CardContent></Card>)}
            </div>
        </>}
        <Card><CardContent className="space-y-4"><div className="flex flex-wrap items-center justify-between gap-2"><h2 className="font-semibold">Daftar Gaji</h2>
            {can_generate && <Button variant="outline" onClick={() => setGenerate(true)}>Generate Gaji Manual</Button>}</div>
            <div className="flex flex-wrap items-center justify-between gap-3">
                <label className="flex items-center gap-2 text-sm">Tampilkan
                    <PageSizeSelect value={pageSize} onChange={next => { setPageSize(next); setPage(0); }} /> data
                </label>
                <Input className="w-full sm:w-64" placeholder="Cari nama atau periode..." value={search}
                    onChange={e => { setSearch(e.target.value); setPage(0); }} />
            </div>
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                {([['#',null],['Nama','name'],['Jabatan','position'],['Periode','start'],['Total Jam Duty','duty'],['Bonus','bonus'],['Status','status'],['Dibayar Oleh','paid_by'],...(can_pay ? [['Aksi',null] as const] : [])] as const).map(([c,key]) =>
                    <TableHead key={c} className="whitespace-nowrap p-3">{key ? <Button variant="ghost" className="h-auto p-0" type="button" onClick={() => sortBy(key)}>{c} {sort.key === key ? sort.desc ? <SortArrowDown aria-hidden className="size-3.5" /> : <SortArrowUp aria-hidden className="size-3.5" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-60" />}</Button> : c}</TableHead>)}
            </TableRow></TableHeader><TableBody>{visible.map((s,i) => <TableRow key={String(s.source) + "-" + s.id} className="border-b">
                {[currentPage*pageSize+i+1,s.name,s.position,`${periodDate(s.start)} – ${periodDate(s.end)}`,dutyLabel(s.medic_id),money(s.bonus),salaryStatus(s),s.paid_by ? s.paid_by + (s.paid_at ? ' · ' + s.paid_at : '') : null].map((v,j) => <TableCell key={j} className="whitespace-nowrap p-3">{v ?? '—'}
                    {j === 6 && s.archive_paid_recorded && <p className="text-muted-foreground text-xs">Arsip SQL mencatat dibayar</p>}</TableCell>)}
                {can_pay && <TableCell className="p-3">{s.status === 'pending' && <Button variant="outline" onClick={() => { pay.reset(); setRecipientQuery(''); pay.clearErrors(); setSelected(s); }}>Bayar</Button>}</TableCell>}
            </TableRow>)}</TableBody></Table>{!filtered.length && <p className="text-muted-foreground p-4">Tidak ada gaji yang sesuai.</p>}</div>
            {salaries.some(s => s.status === 'review') && <p className="text-muted-foreground text-sm">
                Gaji yang perlu pemeriksaan memiliki perbedaan nominal atau riwayat pembayaran. Periksa bukti pembayaran sebelum melakukan tindak lanjut.
            </p>}
            <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
                <span>{filtered.length} data · Halaman {currentPage + 1} / {pages}</span>
                <div className="flex gap-2"><Button variant="outline" disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>Sebelumnya</Button>
                    <Button variant="outline" disabled={currentPage + 1 >= pages} onClick={() => setPage(currentPage + 1)}>Berikutnya</Button></div>
            </div>
            {dutyState === 'error' && <Button variant="outline" onClick={() => setRetry(n => n + 1)}>Muat ulang jam duty</Button>}
            <p className="text-right text-sm font-semibold">Total Bonus Halaman {money(visible.reduce((sum, s) => sum + s.bonus, 0))}</p>
        </CardContent></Card>
        <Dialog open={generate} onOpenChange={setGenerate}><DialogContent><DialogHeader><DialogTitle>Generate Gaji Manual</DialogTitle>
            <DialogDescription>Buat rekap dari transaksi farmasi untuk minggu yang belum memiliki gaji. Periode yang sudah tercatat dilewati.</DialogDescription></DialogHeader>
            {Object.values(gen.errors).map((message,i)=><p role="alert" key={i}>{String(message)}</p>)}
            <Button disabled={gen.processing} onClick={() => gen.post('/dashboard/salaries/generate?unit=' + encodeURIComponent(unit), { onSuccess: () => setGenerate(false) })}>Konfirmasi Generate</Button>
        </DialogContent></Dialog>
        <Dialog open={!!selected} onOpenChange={open => { if (!open) setSelected(null); }}><DialogContent><DialogHeader>
            <DialogTitle>Konfirmasi Pembayaran Gaji</DialogTitle><DialogDescription>{selected?.name} · {money(selected?.bonus ?? 0)}</DialogDescription></DialogHeader>
            <form className="space-y-4" onSubmit={e => { e.preventDefault(); if (selected && !pay.processing && (pay.data.method==='direct' || recipient)) {
                const source = selected.source;
                pay.transform(data => ({ ...data, unit, source, proxy_user_id: data.method === 'titip' ? Number(data.proxy_user_id) : null }));
                pay.post(`/dashboard/salaries/${selected.id}/pay`, { onSuccess: () => setSelected(null) });
            } }}>
                <fieldset className="space-y-2"><legend className="text-sm font-medium">Metode Pembayaran</legend>
                    {['direct','titip'].map(m => <label key={m} className="flex items-center gap-2 text-sm"><input type="radio" checked={pay.data.method === m} onChange={() => pay.setData('method',m)} />{m === 'direct' ? 'Langsung Dibayar' : 'Titip ke'}</label>)}</fieldset>
                {pay.data.method === 'titip' && <div className="grid gap-2 text-sm">
                    <label>Titip ke Siapa
                        <Input placeholder="Ketik minimal dua huruf" autoComplete="off" value={recipientQuery}
                            onChange={e=>{setRecipientQuery(e.target.value);pay.setData('proxy_user_id','');pay.clearErrors();}} />
                    </label>
                    {recipient ? <p role="status">{recipient.position} · Batch {recipient.batch ?? '—'}</p> :
                        recipientQuery.trim().length>=2 && <div className="max-h-48 overflow-y-auto">
                            {!matches.length && <p role="status">Penerima aktif di unit ini tidak ditemukan.</p>}
                            {matches.map(r=><Button key={r.id} type="button" variant="ghost" className="h-auto w-full justify-start whitespace-normal text-left"
                                onClick={()=>{setRecipientQuery(r.name);pay.setData('proxy_user_id',String(r.id));}}>
                                {r.name} · {r.position} · Batch {r.batch ?? '—'}
                            </Button>)}
                        </div>}
                </div>}
                {Object.values(pay.errors).map((message,i)=><p key={i} role="alert" className="text-destructive text-sm">{message}</p>)}
                <Button type="submit" disabled={pay.processing || (pay.data.method==='titip' && !recipient)}>Proses Pembayaran</Button>
            </form>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
