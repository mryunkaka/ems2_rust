import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { PageSizeSelect } from '@/components/table-pagination';
import { ChoiceField, dateRanges, hospitalUnits } from '@/components/choice-field';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Daily = { day: string; transactions: number; medics: number; revenue: number; score: number };
type Ranking = Daily & { medic: number; name: string; under_ten: number; under_sixty: number; same_package: number;
    batches: number; batch_rows: number; max_batch: number; suspicious: number; score: number; level: number; status: string | null;
    question_prompt: string | null; medic_statement: string | null; reviewer_notes: string | null };
type Transaction = { id: number; time: string; consumer: string; package: string; price: number; reason: string; previous_consumer: string | null; previous_package: string | null; previous_time: string | null; gap_seconds: number | null };
type Props = { daily: Daily[]; rankings: Ranking[]; transactions: Transaction[]; range: string; from: string; to: string; unit: string; can_choose_unit: boolean; source: boolean; focus_day: string | null; focus_medic: number | null };
const statuses: Record<string, string> = { pending: 'Menunggu Review', clarified: 'Sudah Dijelaskan',
    manual_entry_after_service: 'Input Setelah Selesai Menjual', system_gap: 'Celah Sistem',
    confirmed_violation: 'Pelanggaran Terkonfirmasi', cleared: 'Bersih' };
const money = (n: number) => '$' + n.toLocaleString('id-ID');
function TableControls({ search, onSearch, page, pages, onPage, size, onSize }: {
    search: string; onSearch: (v: string) => void; page: number; pages: number;
    onPage: (v: number) => void; size: number; onSize: (v: number) => void;
}) {
    return <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
        <label className="flex items-center gap-2">Tampilkan
            <PageSizeSelect value={size} onChange={next => { onSize(next); onPage(0); }} />
        </label>
        <Input className="w-full sm:w-56" placeholder="Cari tabel..." value={search}
            onChange={e => { onSearch(e.target.value); onPage(0); }} />
        <div className="flex items-center gap-2">
            <Button variant="outline" disabled={page === 0} onClick={() => onPage(page - 1)}>Sebelumnya</Button>
            <span>{page + 1} / {pages}</span>
            <Button variant="outline" disabled={page + 1 >= pages} onClick={() => onPage(page + 1)}>Berikutnya</Button>
        </div>
    </div>;
}

export default function PharmacyAudits({ daily, rankings, range, from, to, unit, can_choose_unit, source, focus_day, focus_medic }: Props) {
    const [period, setPeriod] = useState(range);
    const [start, setStart] = useState(from);
    const [end, setEnd] = useState(to);
    const [dailySearch, setDailySearch] = useState('');
    const [rankingSearch, setRankingSearch] = useState('');
    const [dailyPage, setDailyPage] = useState(0);
    const [rankingPage, setRankingPage] = useState(0);
    const [dailySize, setDailySize] = useState(10);
    const [rankingSize, setRankingSize] = useState(10);
    const [dailySort, setDailySort] = useState<{ key: keyof Daily; desc: boolean }>({ key: 'day', desc: true });
    const [rankingSort, setRankingSort] = useState<{ key: 'day' | 'name' | 'level' | 'score'; desc: boolean }>({ key: 'level', desc: true });
    const [detail, setDetail] = useState<Ranking | null>(() => rankings.find(row => row.day === focus_day && row.medic === focus_medic) ?? null);
    const [detailTransactions, setDetailTransactions] = useState<Transaction[]>([]);
    const [detailLoading, setDetailLoading] = useState(false);
    const [detailError, setDetailError] = useState(false);
    const [duty, setDuty] = useState<Record<string, number> | null>(null);
    const [retryDuty, setRetryDuty] = useState(0);
    const [dutyError, setDutyError] = useState(false);
    const [dutyLoading, setDutyLoading] = useState(false);
    const view = source ? 'source' : 'local';
    const focused = rankings.find(row => row.day === focus_day && row.medic === focus_medic);
    const form = useForm({ unit, from, to, view, day: focused?.day ?? '', medic: focused?.medic ?? 0,
        status: focused?.status ?? 'pending', question_prompt: focused?.question_prompt ?? '',
        medic_statement: focused?.medic_statement ?? '', reviewer_notes: focused?.reviewer_notes ?? '' });
    const { status } = usePage<{ status?: string }>().props;
    const url = '/dashboard/pharmacy-billing-audit';
    const dutyIds = [...new Set(rankings.map(row => row.medic).filter(id => id > 0))].sort((a,b) => a-b).join(',');
    useEffect(() => {
        const controller = new AbortController();
        setDuty(null);
        setDutyError(false);
        if (!dutyIds) {
            setDuty({});
            setDutyLoading(false);
            return () => controller.abort();
        }
        setDutyLoading(true);
        const ids = dutyIds.split(',');
        const requests = [];
        for (let i = 0; i < ids.length; i += 100) {
            const query = new URLSearchParams({ from, to, unit, view, medic_ids: ids.slice(i,i+100).join(',') });
            requests.push(fetch(url + '/duty?' + query, { signal: controller.signal, credentials: 'same-origin', headers: { Accept: 'application/json' } })
                .then(r => r.ok ? r.json() : Promise.reject()));
        }
        Promise.allSettled(requests)
            .then(results => {
                if (controller.signal.aborted) return;
                const valid = results.flatMap(r => r.status === 'fulfilled' && r.value.success ? [r.value.seconds] : []);
                setDuty(Object.assign({}, ...valid));
                setDutyError(valid.length !== results.length);
            })
            .finally(() => { if (!controller.signal.aborted) setDutyLoading(false); });
        return () => controller.abort();
    }, [from, to, unit, view, dutyIds, retryDuty]);
    function dutyLabel(id: number) {
        if (id < 1) return 'Tidak tersedia';
        if (dutyLoading) return 'Memuat…';
        const seconds = duty?.[id];
        if (seconds === undefined) return 'Tidak tersedia';
        return Math.floor(seconds / 3600) + ' jam ' + String(Math.floor((seconds % 3600) / 60)).padStart(2, '0') + ' menit';
    }
    const top = Object.values(rankings.reduce<Record<number, { medic: number; name: string; days: number; score: number; dates: string[] }>>((acc, row) => {
        const entry = acc[row.medic] ??= { medic: row.medic, name: row.name, days: 0, score: 0, dates: [] };
        entry.days++; entry.score += row.score; entry.dates.push(row.day);
        return acc;
    }, {})).sort((a, b) => b.score - a.score);
    const dailyRows = daily.filter(r => Object.values(r).join(' ').toLowerCase().includes(dailySearch.toLowerCase()))
        .sort((a,b) => (a[dailySort.key] > b[dailySort.key] ? 1 : a[dailySort.key] < b[dailySort.key] ? -1 : 0) * (dailySort.desc ? -1 : 1));
    const rankingRows = rankings.filter(r => [r.day,r.name,r.level,r.score].join(' ').toLowerCase().includes(rankingSearch.toLowerCase()))
        .sort((a,b) => (a[rankingSort.key] > b[rankingSort.key] ? 1 : a[rankingSort.key] < b[rankingSort.key] ? -1 : 0) * (rankingSort.desc ? -1 : 1)
            || b.day.localeCompare(a.day));
    const dailyPages = Math.max(1, Math.ceil(dailyRows.length / dailySize));
    const rankingPages = Math.max(1, Math.ceil(rankingRows.length / rankingSize));
    const visibleDailyPage = Math.min(dailyPage, dailyPages - 1);
    const visibleRankingPage = Math.min(rankingPage, rankingPages - 1);
    function sortDaily(key: keyof Daily) {
        setDailySort({ key, desc: dailySort.key === key ? !dailySort.desc : true }); setDailyPage(0);
    }
    function sortRanking(key: typeof rankingSort.key) {
        setRankingSort({ key, desc: rankingSort.key === key ? !rankingSort.desc : true }); setRankingPage(0);
    }
    function review(row: Ranking) {
        form.setData({ unit, from, to, view, day: row.day, medic: row.medic, status: row.status ?? 'pending',
            question_prompt: row.question_prompt ?? '', medic_statement: row.medic_statement ?? '', reviewer_notes: row.reviewer_notes ?? '' });
        form.clearErrors(); inspect(row);
    }
    useEffect(() => {
        if (!detail) return;
        const controller = new AbortController();
        setDetailTransactions([]);
        setDetailLoading(true);
        setDetailError(false);
        const query = new URLSearchParams({ from, to, unit, view, medic: String(detail.medic), day: detail.day });
        fetch('/dashboard/pharmacy-billing-audit/transactions?' + query, {
            signal: controller.signal, credentials: 'same-origin', headers: { Accept: 'application/json' },
        }).then(r => {
            if (!r.ok) throw new Error('Detail tidak tersedia');
            return r.json();
        }).then(data => {
            if (!controller.signal.aborted) setDetailTransactions(data.transactions);
        })
            .catch(() => { if (!controller.signal.aborted) setDetailError(true); })
            .finally(() => { if (!controller.signal.aborted) setDetailLoading(false); });
        return () => controller.abort();
    }, [detail, from, to, unit, view]);
    function inspect(row: Ranking) {
        setDetail(row);
    }
    return <><Head title="Pharmacy Billing Audit" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Pharmacy Billing Audit</h1>
            <p className="text-muted-foreground text-sm">Audit pemasukan dan investigasi transaksi farmasi per medis.</p></header>
        <div className="flex flex-wrap gap-2" aria-label="Sumber audit">
            {[true, false].map(value => <Button key={String(value)} variant={source === value ? 'default' : 'outline'}
                aria-pressed={source === value} onClick={() => router.get(url, { range, from, to, unit, view: value ? 'source' : 'local' })}>
                {value ? 'Riwayat EMS2' : 'Transaksi lokal Rust'}
            </Button>)}
        </div>
        {dutyError && <p role="alert">Sebagian jam duty gagal dimuat. <Button variant="outline" onClick={() => setRetryDuty(n => n+1)}>Coba lagi</Button></p>}
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent><form className="flex flex-wrap items-end gap-3" onSubmit={e => {
            e.preventDefault(); router.get(url, period === 'custom' ? { range: period, from: start, to: end, unit, view } : { range: period, unit, view });
        }}>
            <label className="grid gap-1 text-sm">Rentang
                <ChoiceField label="Rentang" value={period} options={dateRanges} onChange={setPeriod} /></label>
            {period === 'custom' && <><label className="grid gap-1 text-sm">Tanggal Awal<Input type="date" required value={start} onChange={e => setStart(e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tanggal Akhir<Input type="date" required value={end} onChange={e => setEnd(e.target.value)} /></label></>}
            {can_choose_unit && <label className="grid gap-1 text-sm">Unit
                <ChoiceField label="Unit" value={unit} options={hospitalUnits}
                    onChange={next => router.get(url, { range, from, to, unit: next, view })} /></label>}
            <Button type="submit">Terapkan</Button>
        </form></CardContent></Card>
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {[['Pemasukan Farmasi', money(daily.reduce((n,r) => n+r.revenue,0))],
                ['Transaksi Farmasi', daily.reduce((n,r) => n+r.transactions,0)], ['Medis Aktif per Hari', daily.reduce((n,r) => n+r.medics,0)], ['Skor Janggal', rankings.reduce((n,r) => n+r.score,0)]].map(([label,value]) =>
                <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}
        </div>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Top Medis Janggal</h2>
            {unit === 'alta' && <p className="text-muted-foreground text-sm">Jam duty hanya ditampilkan jika identitas medis cocok dengan laporan Alta.</p>}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {['Medis','Hari Janggal','Skor','Jam Duty Periode'].map(v => <TableHead className="p-2" key={v}>{v}</TableHead>)}
            </TableRow></TableHeader><TableBody>{top.slice(0, 12).map(r => <TableRow className="border-border border-t" key={r.medic}>
                <TableCell className="p-2">{r.name}<p className="text-muted-foreground">{r.dates.slice(0,3).join(', ')}</p></TableCell><TableCell className="p-2">{r.days}</TableCell><TableCell className="p-2">{r.score}</TableCell><TableCell className="p-2">{dutyLabel(r.medic)}</TableCell>
            </TableRow>)}</TableBody></Table></div>
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Ringkasan Farmasi per Tanggal</h2>
            <TableControls search={dailySearch} onSearch={setDailySearch} page={visibleDailyPage} pages={dailyPages} onPage={setDailyPage} size={dailySize} onSize={setDailySize} />
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="text-muted-foreground">
                <TableRow>{([['Tanggal','day'],['Transaksi','transactions'],['Medis Aktif','medics'],['Pemasukan','revenue'],['Kontribusi Rentang',null],['Skor Janggal','score']] as const).map(([label,key]) =>
                    <TableHead className="p-2" key={label}>{key ? <Button variant="ghost" className="h-auto p-0" type="button" onClick={() => sortDaily(key)}>{label} {dailySort.key === key ? dailySort.desc ? <SortArrowDown aria-hidden className="size-3.5" /> : <SortArrowUp aria-hidden className="size-3.5" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-60" />}</Button> : label}</TableHead>)}</TableRow>
            </TableHeader><TableBody>{dailyRows.slice(visibleDailyPage*dailySize,(visibleDailyPage+1)*dailySize).map(r => <TableRow className="border-border border-t" key={r.day}>
                <TableCell className="p-2">{r.day}</TableCell><TableCell className="p-2">{r.transactions}</TableCell><TableCell className="p-2">{r.medics}</TableCell><TableCell className="p-2">{money(r.revenue)}</TableCell>
                <TableCell className="p-2">{daily.reduce((n,d) => n+d.revenue,0) > 0 ? (100*r.revenue/daily.reduce((n,d) => n+d.revenue,0)).toFixed(1)+'%' : '—'}</TableCell>
                <TableCell className="p-2">{r.score}</TableCell>
            </TableRow>)}</TableBody></Table>{!dailyRows.length && <p className="text-muted-foreground">Tidak ada transaksi pada rentang ini.</p>}</div>
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Ranking Audit Medis per Tanggal</h2>
            <TableControls search={rankingSearch} onSearch={setRankingSearch} page={visibleRankingPage} pages={rankingPages} onPage={setRankingPage} size={rankingSize} onSize={setRankingSize} />
            <p className="text-muted-foreground text-sm">Skor = jeda &lt;10 detik ×12 + 10–59 detik ×5 + paket sama 1–5 menit ×3 + batch per detik ×18 + batch maksimum ×2. Skor merupakan petunjuk untuk pemeriksaan manual.</p>
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="text-muted-foreground">
                <TableRow>{([['Tanggal','day'],['Medis','name'],['Jam Duty Periode',null],['Level','level'],['Pola',null],['Tindak Lanjut',null]] as const).map(([label,key]) =>
                    <TableHead className="whitespace-nowrap p-2" key={label}>{key ? <Button variant="ghost" className="h-auto p-0" type="button" onClick={() => sortRanking(key)}>{label} {rankingSort.key === key ? rankingSort.desc ? <SortArrowDown aria-hidden className="size-3.5" /> : <SortArrowUp aria-hidden className="size-3.5" /> : <SortArrowUpDown aria-hidden className="size-3.5 opacity-60" />}</Button> : label}</TableHead>)}</TableRow>
            </TableHeader><TableBody>{rankingRows.slice(visibleRankingPage*rankingSize,(visibleRankingPage+1)*rankingSize).map(r => <TableRow className="border-border border-t" key={r.day + r.medic}>
                <TableCell className="whitespace-nowrap p-2">{r.day}</TableCell><TableCell className="p-2">{r.name}<p className="text-muted-foreground">{r.transactions} transaksi · {money(r.revenue)}</p></TableCell>
                <TableCell className="p-2">{dutyLabel(r.medic)}</TableCell>
                <TableCell className="p-2"><Badge variant={r.level === 3 ? 'destructive' : 'secondary'}>{['','Perlu Monitor','Perlu Verifikasi','Sangat Janggal'][r.level]}</Badge><p>Skor {r.score}</p></TableCell>
                <TableCell className="whitespace-nowrap p-2">&lt;10 detik: {r.under_ten}<br />10–59 detik: {r.under_sixty}<br />Paket sama: {r.same_package}<br />Batch: {r.batches} / {r.batch_rows} baris</TableCell><TableCell className="p-2"><Badge variant="secondary">{statuses[r.status ?? 'pending']}</Badge></TableCell>
                <TableCell className="flex gap-2 p-2"><Button variant="outline" onClick={() => review(r)}>Review Detail</Button></TableCell>
            </TableRow>)}</TableBody></Table>{!rankingRows.length && <p className="text-muted-foreground">Belum ada pola transaksi janggal pada rentang ini.</p>}</div>
        </CardContent></Card>
        <Dialog open={!!detail} onOpenChange={v => { if (!v) setDetail(null); }}><DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-5xl">
            <DialogHeader><DialogTitle>Investigasi Detail</DialogTitle><DialogDescription>{detail?.name} · {detail?.day}</DialogDescription></DialogHeader>
            {detail && <>
                <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
                    {[[ 'Level Audit', ['', 'Perlu Monitor', 'Perlu Verifikasi', 'Sangat Janggal'][detail.level] ],
                        ['Skor Audit', detail.score], ['Transaksi Mencurigakan', detail.suspicious + ' pola'],
                        ['Batch Same-Second', detail.batches + ' event']].map(([label,value]) =>
                        <div key={label} className="border-border bg-muted/40 rounded-lg border p-3"><p className="text-muted-foreground text-sm">{label}</p><p className="font-semibold">{value}</p></div>)}
                </div>
                <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post(url, { onSuccess: () => setDetail(null) }); }}>
                    <label className="grid gap-1 text-sm">Status Review<ChoiceField label="Status Review" value={form.data.status} disabled={form.processing}
                        options={Object.entries(statuses).map(([value,label]) => ({value,label}))}
                        onChange={value => form.setData('status', value)} /></label>
                    {([['question_prompt','Pertanyaan ke Medis'],['medic_statement','Pernyataan Medis'],['reviewer_notes','Catatan Verifikator']] as const).map(([key,label]) =>
                        <label className="grid gap-1 text-sm" key={key}>{label}<Textarea value={form.data[key]} onChange={e => form.setData(key,e.target.value)} /></label>)}
                    {Object.values(form.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{e}</p>)}
                    {detail.medic < 0 && <p className="text-muted-foreground">Review disimpan pada identitas medis sumber yang belum memiliki tautan akun lokal.</p>}
                    <DialogFooter><Button type="submit" disabled={form.processing || detail.medic === 0}>Simpan Review Investigasi</Button></DialogFooter>
                </form>
                <h3 className="font-semibold">Transaksi dalam Pola Janggal</h3>
                <p className="text-muted-foreground text-sm">Jam duty dan pola transaksi merupakan konteks pemeriksaan. Periksa bukti pelayanan sebelum mengambil keputusan.</p>
                {detailLoading && <p role="status" className="text-muted-foreground">Memuat transaksi…</p>}
                {detailError && <p role="alert" className="text-destructive">Rincian transaksi gagal dimuat.</p>}
                {!detailLoading && !detailError && !detailTransactions.length && <p className="text-muted-foreground">Tidak ada transaksi pada tanggal ini.</p>}
                {!!detailTransactions.length && <div className="border-border min-w-0 rounded-lg border">
                    <Table className="w-full text-left text-sm">
                        <TableHeader className="bg-muted/60"><TableRow>
                            {['Waktu', 'Konsumen', 'Medis', 'Paket', 'Harga', 'Selisih', 'Pola Janggal'].map(label =>
                                <TableHead className="whitespace-nowrap p-3" key={label}>{label}</TableHead>)}
                        </TableRow></TableHeader>
                        <TableBody>{detailTransactions.map(t => <TableRow className="border-border border-t align-top" key={t.id}>
                            <TableCell className="whitespace-nowrap p-3">{t.time}<p className="text-muted-foreground">Sebelumnya {t.previous_time ?? '—'}</p></TableCell>
                            <TableCell className="p-3">{t.consumer}<p className="text-muted-foreground">Sebelumnya {t.previous_consumer ?? '—'}</p></TableCell>
                            <TableCell className="p-3">{detail.name}</TableCell>
                            <TableCell className="p-3">{t.package}<p className="text-muted-foreground">Sebelumnya {t.previous_package ?? '—'}</p></TableCell>
                            <TableCell className="whitespace-nowrap p-3">{money(t.price)}</TableCell>
                            <TableCell className="whitespace-nowrap p-3">{t.gap_seconds ?? '—'} detik</TableCell>
                            <TableCell className="p-3">{t.reason}</TableCell>
                        </TableRow>)}</TableBody>
                    </Table>
                </div>}
            </>}
        </DialogContent></Dialog>
    </main></AppShell></>;
}
