import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Emt = {id:number; name:string; cid:string; target:number; active:boolean; delivered:number; creator:string|null; created:string};
type Delivery = {id:number; name:string; cid:string; unit:string; actor:string; date:string};
const initial = {name:'',cid:'',target:1,active:true};
export default function EmtDoj({items,deliveries,manage,input}:{items:Emt[];deliveries:Delivery[];manage:boolean;input:boolean}) {
    const roster = useSearchableTable(items,{
        Nama:i=>i.name,CID:i=>i.cid,Target:i=>i.target,Diantar:i=>i.delivered,Sisa:i=>Math.max(i.target-i.delivered,0),
        Status:i=>i.delivered>=i.target?'Selesai':i.active?'Berjalan':'Nonaktif','Input Manager':i=>i.creator,
    },'Cari EMT, CID, atau manager',i=>[i.created],{key:'Nama',descending:false});
    const history = useSearchableTable(deliveries,{
        Tanggal:d=>d.date,EMT:d=>d.name,CID:d=>d.cid,Unit:d=>d.unit,Petugas:d=>d.actor,
    },'Cari riwayat pengantaran, petugas, atau unit',undefined,{key:'Tanggal',descending:true});
    const [editing,setEditing] = useState<number|null>(null);
    const [open,setOpen] = useState(false);
    const form = useForm(initial);
    const delivery = useForm({emt_id:''});
    const {status} = usePage<{status?:string}>().props;
    function edit(item?:Emt) {
        setEditing(item?.id ?? null); form.setData(item ? {name:item.name,cid:item.cid,target:item.target,active:item.active} : initial);
        form.clearErrors(); setOpen(true);
    }
    const minTarget = Math.max(1,items.find(item=>item.id===editing)?.delivered ?? 0);
    const completed = items.filter(i => i.delivered>=i.target).length;
    return <><Head title="EMT DOJ" /><AppShell><main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">EMT DOJ</h1><p className="text-muted-foreground text-sm">Monitoring target pengantaran pasien dan riwayat dari seluruh unit.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">{[['Total EMT DOJ',items.length],['Data Aktif',items.filter(i => i.active).length],['Belum Selesai',items.length-completed],['Target Terpenuhi',completed]].map(([k,v]) =>
            <Card key={k}><CardContent><p className="text-muted-foreground text-sm">{k}</p><p className="text-2xl font-semibold">{v}</p></CardContent></Card>)}</div>
        {manage && <Button onClick={() => edit()}>Tambah EMT DOJ</Button>}
        {input && <Card><CardContent><h2 className="mb-3 text-lg font-semibold">Input Pengantaran Pasien</h2>
            <form className="flex flex-wrap gap-3" onSubmit={e => {e.preventDefault(); delivery.post('/dashboard/emt-doj/deliveries',{onSuccess:() => delivery.reset()});}}>
                <FormSelect required className={nativeSelectClass()} value={delivery.data.emt_id} onValueChange={selectedValue => delivery.setData('emt_id',selectedValue)}>
                    <option value="">Pilih EMT DOJ</option>{items.filter(i => i.active && i.delivered<i.target).map(i => <option key={i.id} value={i.id}>{i.name} · {i.cid} · {i.target-i.delivered} tersisa</option>)}</FormSelect>
                <Button type="submit" disabled={delivery.processing}>Simpan Pengantaran</Button>
                {Object.values(delivery.errors).map((e,n) => <p key={n} role="alert" className="text-destructive">{e}</p>)}
            </form></CardContent></Card>}
        <Card><CardContent className="space-y-3"><h2 className="text-lg font-semibold">Daftar EMT DOJ</h2>
            {roster.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>{['Nama','CID','Target','Diantar','Sisa','Status','Input Manager',...(manage?['Aksi']:[])].map(roster.heading)}</TableRow></TableHeader>
                <TableBody>{roster.rows.map(i => <TableRow key={i.id} className="border-border border-b"><TableCell className="p-3">{i.name}<p className="text-muted-foreground text-xs">Dibuat {i.created}</p></TableCell><TableCell className="p-3">{i.cid}</TableCell><TableCell className="p-3">{i.target}</TableCell><TableCell className="p-3">{i.delivered}</TableCell><TableCell className="p-3">{Math.max(0,i.target-i.delivered)}</TableCell>
                    <TableCell className="p-3">{i.delivered>=i.target ? 'Selesai' : i.active ? 'Berjalan' : 'Nonaktif'}</TableCell><TableCell className="p-3">{i.creator ?? '—'}</TableCell>{manage && <TableCell className="p-3"><div className="flex gap-2">
                    <Button size="sm" variant="outline" onClick={() => edit(i)}>Edit</Button><Button size="sm" variant="destructive" onClick={() => {if(window.confirm('Hapus EMT dan seluruh riwayatnya?')) router.post('/dashboard/emt-doj/'+i.id+'/delete');}}>Hapus</Button></div></TableCell>}</TableRow>)}</TableBody></Table></div>
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="text-lg font-semibold">Riwayat Pengantaran</h2>
            {history.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>{['Tanggal','EMT','CID','Unit','Petugas',...(manage?['Aksi']:[])].map(history.heading)}</TableRow></TableHeader>
                <TableBody>{history.rows.map(d => <TableRow key={d.id} className="border-border border-b"><TableCell className="whitespace-nowrap p-3">{d.date}</TableCell><TableCell className="p-3">{d.name}</TableCell><TableCell className="p-3">{d.cid}</TableCell>
                    <TableCell className="p-3">{d.unit}</TableCell><TableCell className="p-3">{d.actor}</TableCell>{manage && <TableCell className="p-3"><Button size="sm" variant="destructive" onClick={() => {if(window.confirm('Hapus riwayat ini?')) router.post('/dashboard/emt-doj/deliveries/'+d.id+'/delete');}}>Hapus</Button></TableCell>}</TableRow>)}</TableBody></Table></div>
        </CardContent></Card>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent><DialogHeader><DialogTitle>{editing ? 'Edit EMT DOJ' : 'Tambah EMT DOJ'}</DialogTitle></DialogHeader>
            <form className="grid gap-3" onSubmit={e => {e.preventDefault(); form.post('/dashboard/emt-doj'+(editing ? '/'+editing : ''),{onSuccess:() => setOpen(false)});}}>
                <label className="grid gap-1 text-sm">Nama Lengkap<Input required maxLength={150} value={form.data.name} onChange={e => form.setData('name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Citizen ID<Input required minLength={6} maxLength={20} pattern="(?=.*[A-Za-z])[A-Za-z0-9]{6,20}" value={form.data.cid} onChange={e => form.setData('cid',e.target.value.replace(/[^a-z0-9]/gi,'').toUpperCase())} /></label>
                <label className="grid gap-1 text-sm">Target Pasien<Input required type="number" min={minTarget} max={1000000} value={form.data.target} onChange={e => form.setData('target',Number(e.target.value))} /></label>
                {editing && <label className="flex items-center gap-2 text-sm"><Checkbox  checked={form.data.active} onCheckedChange={e => form.setData('active',e)} /> Aktif</label>}
                {Object.values(form.errors).map((e,n) => <p key={n} role="alert" className="text-destructive">{e}</p>)}
                <Button type="submit" disabled={form.processing}>Simpan</Button></form></DialogContent></Dialog>
    </main></AppShell></>;
}
