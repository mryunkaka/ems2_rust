import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import React from "react";
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Member = { citizen_id: string; member_name: string | null };
type Item = { id: number; name: string; period: string; active: boolean; scope: string; mode: string; bandage: number; ifaks: number; painkiller: number; notes: string; members: Member[] };
const empty = { name:'', period:'daily', scope:'per_person', mode:'manual', bandage:0, ifaks:0, painkiller:0, notes:'', members:[{ citizen_id:'', member_name:'' }] as Member[] };
const selectClass = 'border-border bg-background rounded-lg border px-3 py-2';

export default function CooperationSettings({ items, unit, prices }: { items: Item[]; unit: string; prices: number[] }) {
    const view = useSearchableTable(items,{
        Instansi:i=>i.name,Anggota:i=>i.members.length,Status:i=>i.active?'Aktif':'Nonaktif',
    },'Cari instansi, nama anggota, atau Citizen ID',i=>[i.notes,...i.members.flatMap(m=>[m.citizen_id,m.member_name])],{key:'Instansi',descending:false});
    const form = useForm(empty);
    const nameInput = React.useRef<HTMLInputElement>(null);
    const [editing, setEditing] = React.useState<number | null>(null);
    const { status } = usePage<{ status?: string }>().props;
    function edit(item: Item) {
        setEditing(item.id);
        form.setData({ name:item.name, period:item.period, scope:item.scope, mode:item.scope==='per_institution'?item.mode:'manual', bandage:item.bandage, ifaks:item.ifaks, painkiller:item.painkiller, notes:item.notes, members:item.members.length ? item.members : empty.members });
        nameInput.current?.focus();
        form.clearErrors();
    }
    function reset() { setEditing(null); form.reset(); form.clearErrors(); }
    function member(index: number, key: keyof Member, value: string) {
        form.setData('members', form.data.members.map((m,i) => i === index ? { ...m, [key]:value } : m));
    }
    const memberIds = form.data.members.map(m=>m.citizen_id.trim().toUpperCase()).filter(Boolean);
    const count = new Set(memberIds).size;
    const repeated = count !== memberIds.length;
    const automatic = form.data.scope==='per_institution' && form.data.mode==='per_member_auto';
    const medicines = (['bandage','ifaks','painkiller'] as const).map((key,index)=>{
        const quantity = form.data[key] * (automatic ? count : 1);
        return {key,quantity,amount:quantity * prices[index]};
    });
    const total = medicines.reduce((sum,row)=>sum+row.amount,0);
    const totalMembers = items.reduce((sum,i) => sum+i.members.length,0);
    return <><Head title="Cooperation Settings" /><AppShell><main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Cooperation Settings</h1>
            <p className="text-muted-foreground text-sm">Kelola instansi, anggota, dan obat gratis untuk unit {unit}.</p></div>
            <Link className="border-border rounded-lg border px-4 py-2 text-sm" href="/dashboard/cooperation-history">Cooperation History</Link></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <div className="grid gap-3 sm:grid-cols-3">{[['Instansi',items.length],['Anggota Aktif',totalMembers],['Jenis Obat Diatur',items.reduce((n,i) => n+[i.bandage,i.ifaks,i.painkiller].filter(v => v>0).length,0)]].map(([label,value]) =>
            <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}</div>
        <div className="grid items-start gap-4 xl:grid-cols-[minmax(320px,420px)_minmax(0,1fr)]">
        <Card><CardContent><h2 className="mb-4 text-lg font-semibold">{editing ? 'Edit Kerjasama' : 'Form Kerjasama'}</h2>
            <form className="grid gap-3" onSubmit={e => { e.preventDefault(); form.post('/dashboard/cooperation-settings'+(editing ? '/'+editing : ''), { onSuccess: reset }); }}>
                <label className="grid gap-1 text-sm">Instansi<Input ref={nameInput} required maxLength={150} value={form.data.name} onChange={e => form.setData('name',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Periode Gratis<FormSelect className={nativeSelectClass(selectClass)} value={form.data.period} onValueChange={selectedValue => form.setData('period',selectedValue)}>
                    <option value="daily">Per Hari</option><option value="weekly">Per Minggu</option><option value="monthly">Per Bulan</option></FormSelect></label>
                <label className="grid gap-1 text-sm">Mode Paket Gratis<FormSelect className={nativeSelectClass(selectClass)} value={form.data.scope} onValueChange={scope => form.setData(data=>({...data,scope,mode:scope==='per_person'?'manual':data.mode}))}>
                    <option value="per_person">Per Orang</option><option value="per_institution">Per Instansi</option></FormSelect></label>
                {form.data.scope==='per_institution' && <label className="grid gap-1 text-sm">Mode Hitung Obat<FormSelect className={nativeSelectClass(selectClass)} value={form.data.mode} onValueChange={selectedValue => form.setData('mode',selectedValue)}>
                    <option value="manual">Manual Hitung</option><option value="per_member_auto">Otomatis x Anggota</option></FormSelect></label>}
                <div className="grid grid-cols-3 gap-2">{(['bandage','ifaks','painkiller'] as const).map((k,i) =>
                    <label key={k} className="grid gap-1 text-sm capitalize">{k}<Input type="number" min={0} max={1000000} required value={form.data[k]} onChange={e => form.setData(k,Number(e.target.value))} /><span className="text-muted-foreground text-xs">${prices[i]} / pcs</span></label>)}</div>
                <section aria-live="polite" className="bg-muted space-y-1 rounded-lg p-3 text-sm">
                    <p className="font-medium">Total obat gratis ${total.toLocaleString('id-ID')}</p>
                    {medicines.filter(m=>form.data[m.key]>0).map(m=><p key={m.key}>
                        {m.key==='ifaks'?'IFAKS':m.key==='bandage'?'Bandage':'Painkiller'} · {automatic && form.data[m.key]+' × '+count+' anggota = '}{m.quantity} pcs
                    </p>)}
                    <p>Kuota {form.data.scope==='per_institution'?1:count}x per periode</p>
                </section>
                <p className="text-sm font-medium">Anggota ({count})</p>
                {repeated && <p className="text-destructive text-sm" role="alert">Citizen ID yang sama terisi lebih dari sekali. Hapus baris ganda sebelum menyimpan.</p>}
                {form.data.members.map((m,i) => <div key={i} className="grid gap-2 sm:grid-cols-2">
                    <Input required minLength={3} maxLength={30} aria-label={'Citizen ID anggota '+(i+1)} placeholder="Citizen ID" value={m.citizen_id} onChange={e => member(i,'citizen_id',e.target.value.replace(/[^a-z0-9]/gi,'').toUpperCase())} />
                    <Input maxLength={150} aria-label={'Nama anggota '+(i+1)} placeholder="Nama anggota" value={m.member_name ?? ''} onChange={e => member(i,'member_name',e.target.value)} />
                    {form.data.members.length>1 && <Button type="button" variant="outline" onClick={() => form.setData('members',form.data.members.filter((_,n) => n!==i))}>Hapus anggota</Button>}</div>)}
                <Button type="button" variant="outline" onClick={() => form.setData('members',[...form.data.members,{ citizen_id:'', member_name:'' }])}>Tambah anggota</Button>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={4000} value={form.data.notes} onChange={e => form.setData('notes',e.target.value)} /></label>
                {Object.values(form.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{e}</p>)}
                <div className="flex gap-2"><Button type="submit" disabled={form.processing || repeated}>Simpan</Button>{editing && <Button type="button" variant="outline" onClick={reset}>Batal</Button>}</div>
            </form></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="text-lg font-semibold">Daftar Kerjasama</h2>
            {view.controls}
            <div className="flex flex-wrap gap-2">{['Instansi','Anggota','Status'].map(key=>
                <Button type="button" key={key} size="sm" variant="outline" onClick={()=>view.changeSort(key)}>
                    {key} {view.sort?.key===key ? view.sort.descending?'↓':'↑':''}
                </Button>)}</div>
            {view.rows.map(i => <div key={i.id} className="border-border space-y-2 rounded-xl border p-4">
                <p className="font-semibold">{i.name} · {i.active ? 'Aktif' : 'Nonaktif'}</p>
                <p className="text-muted-foreground text-sm">{({daily:'Harian',weekly:'Mingguan',monthly:'Bulanan'} as Record<string,string>)[i.period] ?? i.period} · {i.scope==='per_person'?'Per orang':'Per instansi'} · {i.mode==='manual'?'Manual':'Otomatis × anggota'}</p>
                <p className="text-sm">Bandage {i.bandage} · IFAKS {i.ifaks} · Painkiller {i.painkiller}</p>
                <ul className="list-inside list-disc text-sm">{i.members.map(m => <li key={m.citizen_id}>{m.member_name || '—'} · {m.citizen_id}</li>)}</ul>
                {i.notes && <p className="text-sm">{i.notes}</p>}
                <div className="flex flex-wrap gap-2"><Button variant="outline" onClick={() => edit(i)}>Edit</Button>
                    <Button variant="outline" onClick={() => router.post('/dashboard/cooperation-settings/'+i.id+'/status',{ active:!i.active })}>{i.active ? 'Nonaktifkan' : 'Aktifkan'}</Button>
                    <Button variant="destructive" onClick={() => { if (window.confirm('Hapus kerjasama ini?')) router.post('/dashboard/cooperation-settings/'+i.id+'/delete',{}, { onSuccess:reset }); }}>Hapus</Button></div></div>)}
            {!view.total && <p className="text-muted-foreground">Belum ada kerjasama.</p>}</CardContent></Card></div>
    </main></AppShell></>;
}
