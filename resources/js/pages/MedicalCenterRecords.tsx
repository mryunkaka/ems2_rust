import { HospitalName } from '@/components/hospital';
import { Checkbox } from '@/components/ui/checkbox';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router } from '@inertiajs/react';
import { Activity, ArrowUpRight, CalendarDays, Database, FileHeart, Search, ShieldCheck, Stethoscope } from 'lucide-react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/reui/badge';
import { Frame, FrameDescription, FrameHeader, FramePanel, FrameTitle } from '@/components/reui/frame';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

type Row = {
    id: number | null; snapshot: boolean; date: string | null; remote: string | null;
    code: string | null; patient: string; dob: string | null; gender: string | null;
    blood: string | null; location: string | null; operation: string | null;
    diagnosis: string | null; anesthesia: string | null; state: string | null;
};
const columns = ['Tanggal Tindakan', 'ID Remote', 'No. Rekam Medis', 'Nama Pasien', 'DOB', 'Jenis Kelamin', 'Golongan Darah', 'Lokasi', 'Operasi', 'Diagnosis', 'Anestesi', 'Status GET'];

export default function MedicalCenterRecords({ rows, count, page, search, latest, include_api, cache_sync }: {
    rows: Row[]; count: number; page: number; search: string; latest: [string, boolean, number] | null;
    include_api: boolean; cache_sync: [string, number] | null;
}) {
    const [term, setTerm] = useState(search);
    const needsReview = latest?.[0] === 'failed' || latest?.[0] === 'needs_review';
    function go(n: number, include = include_api) {
        router.get('/dashboard/medical-center-records', { search: term, page: n, include_api: include ? 'true' : 'false' });
    }
    const metrics = [
        { label: 'Rekam ditemukan', value: count.toLocaleString('id-ID'), detail: 'Sesuai pencarian', icon: FileHeart },
        { label: 'Halaman GET', value: latest ? String(latest[2]) : '—', detail: 'Sinkronisasi terakhir', icon: Activity },
        { label: 'Cache EMS2', value: cache_sync ? cache_sync[1].toLocaleString('id-ID') : '—', detail: cache_sync ? cache_sync[0] + ' WIB' : 'Belum tersinkron', icon: Database },
    ];
    return <><Head title="Medical Center Records" /><AppShell>
        <main className="@container min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header className="flex flex-wrap items-center gap-3">
                <span className="bg-primary/10 text-primary flex size-12 shrink-0 items-center justify-center rounded-xl"><Stethoscope className="size-6" aria-hidden /></span>
                <div className="min-w-0">
                    <h1 className="text-2xl font-semibold tracking-tight">Medical Center Records</h1>
                    <p className="text-muted-foreground text-sm">Rekam medis <HospitalName /> dari Medical Center · Akses baca saja</p>
                </div>
                <Badge variant="info-light" radius="full" className="ms-auto"><ShieldCheck className="size-3" /> Read only</Badge>
            </header>
            <section aria-label="Ringkasan Medical Center" className="grid grid-cols-1 gap-3 @sm:grid-cols-2 @4xl:grid-cols-3">
                {metrics.map(({ label, value, detail, icon: Icon }) => <Frame key={label} spacing="sm">
                    <FramePanel className="flex flex-col gap-3">
                        <div className="flex items-center justify-between gap-2">
                            <span className="text-muted-foreground text-sm font-medium">{label}</span>
                            <span className="bg-primary/10 text-primary flex size-9 items-center justify-center rounded-lg"><Icon className="size-5" aria-hidden /></span>
                        </div>
                        <div className="text-2xl font-semibold tracking-tight">{value}</div>
                        <p className="text-muted-foreground break-words text-xs">{detail}</p>
                    </FramePanel>
                </Frame>)}
            </section>
            {needsReview && <div role="alert" className="border-destructive/25 bg-destructive/10 text-destructive flex items-start gap-3 rounded-xl border p-4 text-sm">
                <Activity className="mt-0.5 size-4 shrink-0" />
                <div><p className="font-medium">{latest?.[0] === 'failed' ? 'Medical Center GET sedang bermasalah.' : 'Sebagian data Medical Center perlu ditinjau.'}</p>
                    <p>Data yang tampil berasal dari cache terakhir jika tersedia.</p></div>
            </div>}
            <Frame>
                <FrameHeader><FrameTitle className="flex items-center gap-2"><Search className="size-4" /> Pencarian rekam medis</FrameTitle>
                    <FrameDescription>Cari berdasarkan ID, pasien, diagnosis, atau operasi.</FrameDescription></FrameHeader>
                <FramePanel className="space-y-3">
                    <form className="flex flex-col gap-2 sm:flex-row" onSubmit={e => { e.preventDefault(); go(1); }}>
                        <Input aria-label="Cari rekam medis" placeholder="Cari ID, pasien, diagnosis, operasi..." value={term} onChange={e => setTerm(e.target.value)} />
                        <Button type="submit"><Search className="size-4" /> Cari</Button>
                    </form>
                    <label className="flex items-center gap-2 text-sm"><Checkbox  className="accent-primary" checked={include_api} onCheckedChange={e => go(1, e)} /> Tampilkan juga data API tambahan</label>
                </FramePanel>
            </Frame>
            <Frame>
                <FrameHeader><FrameTitle className="flex items-center gap-2"><FileHeart className="size-5" /> Semua Data Medical Center</FrameTitle>
                    <FrameDescription className="flex items-center gap-2"><CalendarDays className="size-4" /> Urutan tindakan terbaru</FrameDescription></FrameHeader>
                <FramePanel className="space-y-4">
                    <div className="min-w-0 rounded-lg border">
                        <Table className="w-full text-left text-sm">
                            <TableHeader className="bg-muted text-muted-foreground"><TableRow>{[...columns, 'Aksi'].map(h => <TableHead scope="col" key={h} className="whitespace-nowrap px-4 py-3 font-medium">{h}</TableHead>)}</TableRow></TableHeader>
                            <TableBody>{rows.map(r => <TableRow key={r.remote ?? r.id} className="border-t transition-colors hover:bg-muted/50">
                                {[r.date, r.remote, r.code, r.patient, r.dob, r.gender, r.blood, r.location, r.operation, r.diagnosis, r.anesthesia, r.state].map((v, i) =>
                                    <TableCell key={i} className={'whitespace-nowrap px-4 py-3 ' + (i === 3 ? 'font-medium' : '')}>{v || '—'}</TableCell>)}
                                <TableCell className="px-4 py-3"><Button variant="outline" size="sm" render={<Link href={r.snapshot ? '/dashboard/medical-center-records/source/' + encodeURIComponent(r.remote ?? '') : '/dashboard/medical-records/' + r.id} />}>
                                    Buka <ArrowUpRight className="size-3.5" /></Button></TableCell>
                            </TableRow>)}</TableBody>
                        </Table>
                    </div>
                    {!rows.length && <p className="text-muted-foreground text-sm">Tidak ada data yang sesuai.</p>}
                    <div className="flex flex-wrap items-center gap-3">
                        <Button variant="outline" disabled={page <= 1} onClick={() => go(page - 1)}>Sebelumnya</Button>
                        <span className="text-muted-foreground text-sm">Halaman {page} · {count.toLocaleString('id-ID')} data</span>
                        <Button variant="outline" disabled={page * 100 >= count} onClick={() => go(page + 1)}>Berikutnya</Button>
                    </div>
                </FramePanel>
            </Frame>
        </main>
    </AppShell></>;
}
