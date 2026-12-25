import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, router } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Row = { id: number; name: string; position: string | null; total: number; field: number; emergency: number;
    standby: number; meeting: number; visit: number; rest: number; other: number; seconds: number; contribution_score: number | null };
type Assignment = { code: string; status: string; location: string | null; coordinate: string | null; coordination: string | null; note: string | null; start: string; end: string | null; seconds: number };
type Props = { unit: string; can_choose_unit: boolean; rows: Row[]; history: Assignment[]; range: string; from: string; to: string; medic: number | null };
function duration(seconds: number) {
    if (seconds < 60) return `${seconds} detik`;
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return `${minutes} menit`;
    const hours = Math.floor(minutes / 60);
    return `${hours} jam${minutes % 60 ? ` ${minutes % 60} menit` : ''}`;
}
export default function DispatcherMonitoring({ unit, can_choose_unit, rows, history, range, from, to, medic }: Props) {
    const [period,setPeriod] = useState(range);
    const [start,setStart] = useState(from);
    const [end,setEnd] = useState(to);
    const applied = {unit,range,...(range === 'custom' ? {from,to} : {})};
    const view = useSearchableTable(rows, {
        Nama:r=>r.name, Jabatan:r=>r.position, 'Total Tugas':r=>r.total, 'Respon Lapangan':r=>r.field,
        'Bantu IGD':r=>r.emergency, Standby:r=>r.standby, Rapat:r=>r.meeting, Kunjungan:r=>r.visit,
        Istirahat:r=>r.rest, Lainnya:r=>r.other, 'Total Durasi':r=>r.seconds, 'Skor Kontribusi':r=>r.contribution_score,
    }, 'Cari nama atau jabatan', r=>[duration(r.seconds)], {key:'Total Tugas',descending:true},25);
    const selected = rows.find(r => r.id === medic);
    const base = '/dashboard/dispatcher-monitoring';
    const labels = ['Total Tugas','Respon Lapangan','Bantu IGD','Standby','Rapat','Kunjungan','Istirahat','Lainnya'];
    return <><Head title="Dispatcher Monitoring" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Dispatcher Monitoring</h1><p className="text-muted-foreground text-sm">Rekap aktivitas dan durasi tugas medis per unit.</p></header>
        <Card><CardContent><form className="flex flex-wrap items-end gap-3" onSubmit={e => { e.preventDefault();
            router.get(base, period === 'custom' ? {unit,range:period,from:start,to:end} : {unit,range:period}); }}>
            {can_choose_unit && <label className="grid gap-1 text-sm">Unit<FormSelect value={unit}
                onValueChange={selectedValue => router.get(base,{...applied,unit:selectedValue})}
                className={nativeSelectClass()}>
                <option value="roxwood">Roxwood</option><option value="alta">Alta</option></FormSelect></label>}
            <label className="grid gap-1 text-sm">Rentang<FormSelect value={period} onValueChange={selectedValue => setPeriod(selectedValue)} className={nativeSelectClass()}>
                {Object.entries({today:'Hari Ini',yesterday:'Kemarin',last7:'7 Hari Terakhir',week1:'3 Minggu Lalu',week2:'2 Minggu Lalu',week3:'Minggu Lalu',week4:'Minggu Ini',month1:'Bulan Ini',custom:'Custom'}).map(([k,v]) =>
                    <option value={k} key={k}>{v}</option>)}</FormSelect></label>
            {period === 'custom' && <><label className="grid gap-1 text-sm">Dari<Input required type="date" value={start} onChange={e => setStart(e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Sampai<Input required type="date" value={end} onChange={e => setEnd(e.target.value)} /></label></>}
            <Button type="submit">Terapkan</Button>
        </form></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Rekap Aktivitas · {from} – {to}</h2>
            {view.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="text-muted-foreground"><TableRow>
                {['Nama','Jabatan',...labels,'Total Durasi','Skor Kontribusi','Aksi'].map(view.heading)}
            </TableRow></TableHeader><TableBody>{view.rows.map(r =>
                <TableRow className="border-border border-t" key={r.id}><TableCell className="whitespace-nowrap p-2">{r.name}</TableCell><TableCell className="p-2">{r.position ?? '—'}</TableCell>
                    {[r.total,r.field,r.emergency,r.standby,r.meeting,r.visit,r.rest,r.other].map((n,i) => <TableCell key={i} className="p-2">{n}</TableCell>)}
                    <TableCell className="whitespace-nowrap p-2">{duration(r.seconds)}</TableCell>
                    <TableCell className="whitespace-nowrap p-2"><Badge variant="secondary" className={r.contribution_score === null ? undefined :
                        r.contribution_score >= 50 ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300' :
                        r.contribution_score >= 20 ? 'bg-amber-100 text-amber-800 dark:bg-amber-950 dark:text-amber-300' :
                        'bg-red-100 text-red-800 dark:bg-red-950 dark:text-red-300'}>
                        {r.contribution_score === null ? '—' : `${r.contribution_score}%`}</Badge></TableCell>
                    <TableCell className="p-2"><Button variant="outline" onClick={() =>
                        router.get(base,{...applied,medic:r.id},{preserveScroll:true,preserveState:true})}>Riwayat</Button></TableCell></TableRow>)}</TableBody></Table></div>
            <p className="text-muted-foreground text-sm">Skor kontribusi adalah persentase tugas Respon Lapangan, Bantu IGD, dan Standby dari seluruh tugas dalam rentang.</p>
        </CardContent></Card>
        <Dialog open={!!selected} onOpenChange={v => { if (!v) router.get(base,applied,{preserveScroll:true,preserveState:true}); }}>
            <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-5xl"><DialogHeader><DialogTitle>Dispatcher History</DialogTitle>
                <DialogDescription>{selected?.name}</DialogDescription></DialogHeader>
                <div className="min-w-0"><Table className="w-full text-left text-sm">
                    <TableHeader className="text-muted-foreground"><TableRow>{['Kode','Status','Info','Mulai','Selesai','Durasi'].map(label =>
                        <TableHead key={label} className="whitespace-nowrap p-2">{label}</TableHead>)}</TableRow></TableHeader>
                    <TableBody>{history.map(h => <TableRow key={h.code} className="border-border border-t align-top">
                        <TableCell className="whitespace-nowrap p-2">{h.code}</TableCell><TableCell className="whitespace-nowrap p-2">{h.status}</TableCell>
                        <TableCell className="min-w-40 p-2">{[h.location, h.coordinate && `Koordinat: ${h.coordinate}`,
                            h.coordination && `Koordinasi: ${h.coordination}`, h.note && `Catatan: ${h.note}`].filter(Boolean).join(' | ') || '—'}</TableCell>
                        <TableCell className="whitespace-nowrap p-2">{h.start}</TableCell><TableCell className="whitespace-nowrap p-2">{h.end ?? 'Masih Aktif'}</TableCell>
                        <TableCell className="whitespace-nowrap p-2">{duration(h.seconds)}</TableCell></TableRow>)}</TableBody>
                </Table></div>
                {!history.length && <p className="text-muted-foreground">Tidak ada riwayat pada rentang ini.</p>}
            </DialogContent>
        </Dialog>
    </main></AppShell></>;
}
