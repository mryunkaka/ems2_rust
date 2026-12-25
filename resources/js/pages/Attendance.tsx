import { HospitalName } from '@/components/hospital';
import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, router } from '@inertiajs/react';
import { CalendarClock, Download, Star } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Row = { id: number; name: string; citizen_id: string | null; position: string | null; sessions: number; seconds: number; last_duty: string | null; formatted_time?: string | null; rank?: number | null; awards?: { month: string; rank: number }[] };
type WorkSession = { start: string; end: string | null; seconds: number; active: boolean; started_at_ms: number };
type WorkSummary = { period_seconds: number; all_seconds: number; today_sessions: WorkSession[]; needs_review: boolean };
type Props = { rows: Row[]; start: string; end: string; range: string; report: boolean; source?: boolean; error?: string | null; work_summary?: WorkSummary | null };
const positions: Record<string, string> = {
    trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Assistant', general_practitioner: 'General Practitioner', specialist: 'Specialist',
};
function clockDuration(seconds: number) {
    return `${String(Math.floor(seconds / 3600)).padStart(2, '0')}:${String(Math.floor(seconds / 60) % 60).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
}
function duration(seconds: number) {
    const minutes = Math.floor(seconds / 60);
    return `${String(Math.floor(minutes / 60)).padStart(2, '0')} Jam ${String(minutes % 60).padStart(2, '0')} Menit`;
}

export default function Attendance({ rows, start, end, range, report, source = false, error, work_summary }: Props) {
    const [period, setPeriod] = useState(range);
    const [from, setFrom] = useState(start);
    const [to, setTo] = useState(end);
    const [now, setNow] = useState(() => Date.now());
    const hasActiveSession = work_summary?.today_sessions.some(session => session.active);
    useEffect(() => {
        setPeriod(range);
        setFrom(start);
        setTo(end);
    }, [range, start, end]);
    useEffect(() => {
        if (!hasActiveSession) return;
        const timer = window.setInterval(() => setNow(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, [hasActiveSession]);
    const list = useSearchableTable(rows.map((row,index) => ({...row, rankNumber:index+1})), {
        'Nama Medis': r => r.name, Jabatan: r => positions[r.position ?? ''] ?? r.position,
        'Total Sesi': r => r.sessions, 'Total Jam Online': r => r.seconds, 'Total Jam': r => r.seconds,
        'Citizen ID': r => report ? r.citizen_id : null, Rank: r => report ? r.rankNumber : null,
        'Duty Terakhir': r => report ? r.last_duty : null,
    }, 'Cari medis atau jabatan', r => [report ? r.formatted_time ?? duration(r.seconds) : clockDuration(r.seconds)],
    report ? null : {key:'Total Jam Online',descending:true});
    function filter(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const path = report ? '/dashboard/attendance-report' : '/dashboard/web-work-hours';
        router.get(path, { range: period, ...(!report ? { view: source ? 'source' : 'local' } : {}), ...((report || period === 'custom') ? { start: from, end: to } : {}) }, {
            onSuccess: list.reset,
        });
    }
    const title = report ? 'Attendance Report' : 'Web Work Hours';
    return <>
        <Head title={title} />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="space-y-1">
                    <p className="text-muted-foreground flex items-center gap-2 text-sm"><CalendarClock className="size-4" /> <HospitalName /> Hospital</p>
                    <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                    <p className="text-muted-foreground text-sm">Rekap sesi dan total jam online tenaga medis.</p>
                </header>
                {!report && <div className="flex flex-wrap gap-2" aria-label="Sumber jam kerja">
                    {[false, true].map(value => <Button key={String(value)} variant={source === value ? 'default' : 'outline'}
                        aria-pressed={source === value} onClick={() => router.get('/dashboard/web-work-hours', {
                            range, view: value ? 'source' : 'local', ...(range === 'custom' ? { start, end } : {}),
                        })}>{value ? 'Riwayat gabungan' : 'Data operasional Rust'}</Button>)}
                    {source && <p className="text-muted-foreground w-full text-sm">Riwayat EMS2 digabung dengan sesi lokal yang belum tercatat di riwayat sumber.</p>}
                </div>}
                {work_summary && <>
                    {work_summary.needs_review && <p role="status" className="rounded-xl border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
                        Ada riwayat jam kerja yang perlu diperiksa. Total tetap memakai durasi tersimpan. Hubungi pengelola untuk memeriksa sesi yang tumpang tindih atau berbeda.
                    </p>}
                    <div className="grid gap-3 sm:grid-cols-2">
                        {[['Total Jam Kerja Periode', work_summary.period_seconds], ['Akumulasi Jam Pengguna Web', work_summary.all_seconds]].map(([label, seconds]) =>
                            <Card key={String(label)}><CardContent className="space-y-1">
                                <p className="text-muted-foreground text-sm">{label}</p>
                                <p className="font-mono text-2xl font-semibold">{clockDuration(Number(seconds))}</p>
                            </CardContent></Card>)}
                    </div>
                    <Card><CardContent className="space-y-3">
                        <h2 className="font-semibold">Sesi Hari Ini · {work_summary.today_sessions.length} sesi</h2>
                        {work_summary.today_sessions.length === 0 ? <p className="text-muted-foreground text-sm">Belum ada sesi hari ini.</p> :
                            <div className="min-w-0"><Table className="w-full text-left text-sm">
                                <TableHeader><TableRow>{['#', 'Mulai', 'Selesai', 'Durasi', 'Status'].map(label => <TableHead key={label} className="p-2">{label}</TableHead>)}</TableRow></TableHeader>
                                <TableBody>{work_summary.today_sessions.map((session, index) => <TableRow className="border-t" key={index}>
                                    <TableCell className="p-2">{index + 1}</TableCell><TableCell className="p-2">{session.start}</TableCell>
                                    <TableCell className="p-2">{session.end ?? 'Aktif'}</TableCell><TableCell className="p-2 font-mono">{clockDuration(session.active ? Math.max(0, Math.floor((now - session.started_at_ms) / 1000)) : session.seconds)}</TableCell>
                                    <TableCell className="p-2">{session.active ? 'Online' : 'Offline'}</TableCell>
                                </TableRow>)}</TableBody>
                            </Table></div>}
                    </CardContent></Card>
                </>}
                {error && <p role="alert" className="border-destructive/40 bg-destructive/10 text-destructive rounded-xl border p-4 text-sm">{error}</p>}
                <Card>
                    <div className="border-b px-4 pb-4 sm:px-6">
                        <form onSubmit={filter} className="flex flex-wrap items-end gap-3">
                            <label className="grid gap-1 text-sm">{report ? 'Jenis Laporan' : 'Periode'}
                                <FormSelect className={nativeSelectClass()} value={period} onValueChange={selectedValue => setPeriod(selectedValue)}>
                                    {report ? <>
                                        <option value="daily">Harian</option><option value="weekly">Mingguan</option><option value="monthly">Bulanan</option>
                                    </> : <>
                                        <option value="current_week">Minggu ini</option><option value="last_week">Minggu lalu</option>
                                    </>}
                                    <option value="custom">Custom</option>
                                </FormSelect>
                            </label>
                            {((report && period === 'daily') || period === 'custom') && (
                                <label className="grid gap-1 text-sm">{period === 'custom' ? 'Dari tanggal' : 'Tanggal acuan'}
                                    <Input required type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
                                </label>
                            )}
                            {period === 'custom' && <>
                                <label className="grid gap-1 text-sm">Sampai<Input required type="date" min={from} value={to} onChange={(e) => setTo(e.target.value)} /></label>
                            </>}
                            <Button type="submit" variant="outline">Terapkan</Button>
                            {report && <a className={buttonVariants({ variant: 'outline' })} href={'/dashboard/attendance-report/export?' + new URLSearchParams({ range: period, start: from, end: to })} download>
                                    <Download className="size-4" /> Download Excel
                            </a>}
                        </form>
                    </div>
                    <CardContent className="space-y-4 pt-4">
                        {list.controls}
                        <div className="min-w-0 rounded-xl border">
                            <Table className="w-full text-left text-sm">
                                <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                    {(report ? ['Rank', 'Nama Medis', 'Citizen ID', 'Jabatan', 'Total Jam', 'Total Sesi', 'Duty Terakhir'] :
                                        ['#', 'Nama Medis', 'Jabatan', 'Total Sesi', 'Total Jam Online']).map(list.heading)}
                                </TableRow></TableHeader>
                                <TableBody className="divide-y">
                                    {list.filtered.length === 0 ? <TableRow><TableCell colSpan={7} className="text-muted-foreground px-4 py-8 text-center">Tidak ada data pada periode ini.</TableCell></TableRow> :
                                        list.rows.map((row, i) => <TableRow key={row.id}
                                            className={report && row.rank ? ({ 1: 'bg-amber-100/60 dark:bg-amber-950/30', 2: 'bg-slate-100 dark:bg-slate-800/40', 3: 'bg-orange-100/60 dark:bg-orange-950/30' }[row.rank] ?? '') : ''}>
                                            {(report ? [row.rankNumber, row.name, row.citizen_id ?? '—', positions[row.position ?? ''] ?? row.position ?? '—',
                                                row.formatted_time ?? duration(row.seconds), row.sessions, row.last_duty ?? '—'] :
                                                [list.offset + i + 1, row.name, positions[row.position ?? ''] ?? row.position ?? '—', row.sessions, clockDuration(row.seconds)]).map((value, j) =>
                                                <TableCell key={j} className="whitespace-nowrap px-4 py-3">{value}
                                                    {report && j === 1 && row.awards?.map(award => <span key={award.month} title={`Peringkat ${award.month}: ${award.rank}`} className="ml-1 inline-flex">
                                                        <Star className={`size-4 fill-current ${award.rank === 1 ? 'text-amber-500' : award.rank === 2 ? 'text-slate-400' : 'text-orange-600'}`} />
                                                    </span>)}
                                                </TableCell>)}
                                        </TableRow>)}
                                </TableBody>
                            </Table>
                        </div>
                        </CardContent>
                </Card>
            </main>
        </AppShell>
    </>;
}
