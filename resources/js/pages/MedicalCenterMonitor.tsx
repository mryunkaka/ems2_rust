import { Head, Link, router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';

type Run = {status:string; started:string; finished:string; pages:number; received:number; stored:number; skipped:number; has_error:boolean};
type Props = {configured:boolean;unit:string; counts:{synced:number; needs_review:number; stale:number; failed:number}; latest:Run | null};

export default function MedicalCenterMonitor({unit,counts,latest,configured}:Props) {
    const [processing,setProcessing]=useState(false);
    const {status}=usePage<{status?:string}>().props;
    return <><Head title="Medical Center Monitoring" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Medical Center Monitoring</h1>
                <p className="text-muted-foreground text-sm">Status cache read-only untuk hospital={unit}.</p></div>
                <div className="flex flex-wrap gap-2"><Link href="/dashboard/medical-center-records" className="border-border rounded-lg border px-4 py-2 text-sm">Medical Center Records</Link>
                <Button disabled={!configured||processing} onClick={()=>{if(confirm('Jalankan GET Medical Center sekarang?'))router.post('/dashboard/medical-center-monitoring/pull',{},{
                    onStart:()=>setProcessing(true),onFinish:()=>setProcessing(false)});}}>{processing?'Menyinkronkan…':'GET Sekarang'}</Button></div></header>
            {status&&<p role="status">{status}</p>}
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                {[['Synced',counts.synced],['Needs Review',counts.needs_review],['Stale',counts.stale],['Failed Run',counts.failed]].map(([label,value]) =>
                    <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p>
                        <p className="text-2xl font-semibold">{Number(value).toLocaleString('id-ID')}</p></CardContent></Card>)}
            </div>
            <Card><CardContent><h2 className="mb-3 font-semibold">GET pull terakhir</h2>
                {latest ? <dl className="divide-border divide-y text-sm">
                    {[['Status',<Badge key="status" variant={latest.status === 'failed' ? 'destructive' : 'secondary'}>{latest.status}</Badge>],
                      ['Mulai',latest.started],['Selesai',latest.finished],['Halaman',latest.pages],
                      ['Response',latest.received],['Disimpan/diperbarui',latest.stored],['Dilewati',latest.skipped],
                      ['Error',latest.has_error ? 'Terjadi kesalahan pada sinkronisasi terakhir' : '—']].map(([label,value]) =>
                        <div className="grid grid-cols-1 gap-1 py-3 sm:grid-cols-2" key={String(label)}>
                            <dt className="text-muted-foreground">{label}</dt><dd>{value}</dd></div>)}
                </dl> : <p className="text-muted-foreground">Belum ada riwayat sinkronisasi.</p>}
                {!configured&&<p className="text-muted-foreground mt-4 text-sm">Konfigurasi endpoint dan token Medical Center belum tersedia di server.</p>}
            </CardContent></Card>
        </main>
    </AppShell></>;
}
