import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Institution = { id:number; name:string };
type Row = { date:string; institution:string; institution_id:number; member:string; citizen:string; medic:string; position:string; packages:string; count:number; discount:number; period:string };
type Props = { institutions:Institution[]; rows:Row[]; from:string; to:string; range:string; institution_id:number|null; institutions_count:number; members_count:number; discount:number };
const money = (n:number) => '$'+n.toLocaleString('id-ID');
const select = 'border-border bg-background rounded-lg border px-3 py-2';
export default function CooperationHistory(p:Props) {
    const view = useSearchableTable(p.rows,{
        'Tanggal & Jam':r=>r.date,Instansi:r=>r.institution,Anggota:r=>r.member,'Paket Gratis':r=>r.packages,
        Item:r=>r.count,'Nilai Gratis':r=>r.discount,Periode:r=>r.period,'Petugas Medis':r=>r.medic,
    }, 'Cari anggota, Citizen ID, instansi, atau paket', r=>[r.citizen,r.position], {key:'Tanggal & Jam',descending:true});
    const [range,setRange] = useState(p.range);
    const [from,setFrom] = useState(p.from);
    const [to,setTo] = useState(p.to);
    const [institution,setInstitution] = useState(p.institution_id?.toString() ?? '');
    const params = { range, ...(range==='custom' ? {from,to} : {}), ...(institution ? {institution_id:institution} : {}) };
    const exportParams = { range:p.range, ...(p.range==='custom' ? {from:p.from,to:p.to} : {}), ...(p.institution_id ? {institution_id:String(p.institution_id)} : {}) };
    return <><Head title="Cooperation History" /><AppShell><main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Cooperation History</h1>
            <p className="text-muted-foreground text-sm">Riwayat pengambilan paket gratis kerja sama instansi.</p></div>
            <Link href="/dashboard/cooperation-settings" className="border-border rounded-lg border px-4 py-2 text-sm">Cooperation Settings</Link></header>
        <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">{[['Transaksi Gratis',p.rows.length],['Instansi',p.institutions_count],['Anggota Ambil',p.members_count],['Nilai Gratis',money(p.discount)]].map(([k,v]) =>
            <Card key={k}><CardContent><p className="text-muted-foreground text-sm">{k}</p><p className="text-2xl font-semibold">{v}</p></CardContent></Card>)}</div>
        <Card><CardContent className="space-y-4"><div className="flex flex-wrap items-center justify-between gap-2"><h2 className="text-lg font-semibold">Filter History Paket Gratis</h2>
            <a className="border-border rounded-lg border px-3 py-2 text-sm" href={'/dashboard/cooperation-history/export?'+new URLSearchParams(exportParams).toString()}>Export Excel</a></div>
            <form className="flex flex-wrap items-end gap-3" onSubmit={e => {e.preventDefault(); router.get('/dashboard/cooperation-history',params);}}>
                <label className="grid gap-1 text-sm">Rentang<FormSelect className={nativeSelectClass(select)} value={range} onValueChange={selectedValue => setRange(selectedValue)}>
                    {[['week1','3 Minggu Lalu'],['week2','2 Minggu Lalu'],['week3','Minggu Lalu'],['week4','Minggu Ini'],['month1','Bulan Ini'],['custom','Custom']].map(([v,l]) => <option key={v} value={v}>{l}</option>)}</FormSelect></label>
                {range==='custom' && <><label className="grid gap-1 text-sm">Tanggal Awal<Input type="date" required value={from} onChange={e => setFrom(e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Tanggal Akhir<Input type="date" min={from} required value={to} onChange={e => setTo(e.target.value)} /></label></>}
                <label className="grid gap-1 text-sm">Instansi<FormSelect className={nativeSelectClass(select)} value={institution} onValueChange={selectedValue => setInstitution(selectedValue)}>
                    <option value="">Semua Instansi</option>{p.institutions.map(i => <option key={i.id} value={i.id}>{i.name}</option>)}</FormSelect></label>
                <Button type="submit">Terapkan</Button></form></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="text-lg font-semibold">Daftar History Paket Gratis</h2>
            {view.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>{['Tanggal & Jam','Instansi','Anggota','Paket Gratis','Item','Nilai Gratis','Periode','Petugas Medis'].map(view.heading)}</TableRow></TableHeader>
                <TableBody>{view.rows.map((r,i) => <TableRow key={i} className="border-border border-b"><TableCell className="whitespace-nowrap p-3">{r.date}</TableCell><TableCell className="p-3">{r.institution}</TableCell>
                    <TableCell className="p-3">{r.member}<div className="text-muted-foreground">{r.citizen}</div></TableCell><TableCell className="p-3">{r.packages}</TableCell><TableCell className="p-3">{r.count} paket</TableCell>
                    <TableCell className="p-3">{money(r.discount)}</TableCell><TableCell className="p-3">{r.period}</TableCell><TableCell className="p-3">{r.medic}<div className="text-muted-foreground">{r.position}</div></TableCell></TableRow>)}</TableBody></Table></div>
            {!view.total && <p className="text-muted-foreground">Belum ada history paket gratis pada filter yang dipilih.</p>}</CardContent></Card>
    </main></AppShell></>;
}
