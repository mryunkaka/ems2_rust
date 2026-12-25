import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Metric = { label:string; value:number };
type Props = { metrics:Metric[]; first:string; last:string; range:string; unit:string };
const ranges:Record<string,string> = { today:'Hari Ini', yesterday:'Kemarin', last7:'7 Hari Terakhir',
    week1:'3 Minggu Lalu',week2:'2 Minggu Lalu',week3:'Minggu Lalu',week4:'Minggu Ini',month1:'Bulan Ini',custom:'Rentang Custom' };

export default function TraineeDashboard({metrics,first,last,range,unit}:Props) {
    const { status } = usePage<{ status?: string }>().props;
    const [period,setPeriod] = useState(range);
    const [from,setFrom] = useState(first);
    const [to,setTo] = useState(last);
    return <><Head title="Dashboard" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        {status && <p role="status" className="rounded-xl border p-3 text-sm">{status}</p>}
        <header><h1 className="text-2xl font-semibold">Dashboard</h1><p className="text-muted-foreground text-sm">{unit} · {first} – {last}</p></header>
        <Card><CardContent><form className="flex flex-wrap items-end gap-3" onSubmit={e => {
            e.preventDefault(); router.get('/dashboard',{range:period,...(period === 'custom' ? {from,to} : {})});
        }}><label className="grid gap-1 text-sm">Rentang<FormSelect className={nativeSelectClass()}
            value={period} onValueChange={selectedValue => setPeriod(selectedValue)}>{Object.entries(ranges).map(([v,l]) => <option key={v} value={v}>{l}</option>)}</FormSelect></label>
            {period === 'custom' && <><label className="grid gap-1 text-sm">Tanggal Awal<Input required type="date" value={from} onChange={e => setFrom(e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tanggal Akhir<Input required type="date" min={from} value={to} onChange={e => setTo(e.target.value)} /></label></>}
            <Button type="submit">Terapkan</Button></form></CardContent></Card>
        <h2 className="text-lg font-semibold">Rekap Medis</h2>
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{metrics.map(m => <Card key={m.label}><CardContent>
            <p className="text-muted-foreground text-sm">{m.label}</p><p className="text-2xl font-semibold">{m.value.toLocaleString('id-ID')}</p>
        </CardContent></Card>)}</div>
    </main></AppShell></>;
}
