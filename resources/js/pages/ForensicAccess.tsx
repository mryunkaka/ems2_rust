import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

const groups:Record<string,string[]>={
    'Halaman':['can_view_forensic_medics'],
    'Rekam Medis Private':['can_view_all','can_view_own','can_create','can_edit','can_delete'],
    'Pasien Private':['patients_view_all','patients_view_own','patients_create','patients_edit','patients_delete'],
    'Visum':['visum_view_all','visum_view_own','visum_create','visum_edit','visum_delete'],
    'Arsip':['archive_view_all','archive_view_own','archive_create','archive_edit','archive_delete'],
};
const labels:Record<string,string>={can_view_all:'Lihat Semua',can_view_own:'Lihat Sendiri',can_create:'Tambah',can_edit:'Edit',can_delete:'Hapus',can_view_forensic_medics:'List Medis',can_view_private_patients:'Data Pasien Private',
    can_view_visum_results:'Hasil Visum',can_view_archive:'Arsip',view_all:'Lihat Semua',view_own:'Lihat Sendiri',create:'Tambah',edit:'Edit',delete:'Hapus'};
const fields=Object.values(groups).flat();
type Grant={user_id:number;name:string;division:string|null;permissions:Record<string,boolean>};
type Props={grants:Grant[];people:{id:number;name:string;division:string|null}[]};
export default function ForensicAccess({grants,people}:Props) {
    const {status}=usePage<{status?:string}>().props;
    const [editing,setEditing]=useState(false);
    const [search,setSearch]=useState('');
    const [expanded,setExpanded]=useState<string[]>([]);
    const [locked,setLocked]=useState(false);
    const list=useSearchableTable(grants,{
        Nama:g=>g.name,Divisi:g=>g.division,Izin:g=>fields.filter(f=>g.permissions[f]).length,
    },'Cari nama, divisi, atau halaman',g=>Object.entries(groups).filter(([,items])=>items.some(f=>g.permissions[f])).map(([group])=>group));
    function selectUser(id:number) {
        const existing=grants.find(g=>g.user_id===id);
        const permissions=blank();
        for (const field of fields) permissions[field]=!!existing?.permissions[field];
        setExpanded(Object.keys(groups).filter(group=>groups[group].some(f=>permissions[f])));
        form.setData({user_id:id,permissions});
        form.clearErrors();
    }
    const blank=()=>Object.fromEntries(fields.map(f=>[f,false])) as Record<string,boolean>;
    const form=useForm({user_id:0,permissions:blank()});
    function open(g?:Grant) {
        setLocked(!!g);setSearch('');selectUser(g?.user_id ?? 0);
        form.clearErrors();setEditing(true);
    }
    return <><Head title="Forensic Access Management" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Forensic Access Management</h1>
            <p className="text-muted-foreground text-sm">Kelola izin per halaman dan tindakan untuk data forensik.</p></div>
            <Button onClick={()=>open()}>Tambah Izin</Button></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4">{list.controls}{list.sortControls}
            {!list.total && <p>Tidak ada izin yang sesuai.</p>}
            {list.rows.map(g=><div key={g.user_id} className="border-border flex flex-wrap items-center justify-between gap-2 border-b py-3">
                <div><p className="font-medium">{g.name}</p><p className="text-muted-foreground text-sm">{g.division ?? '—'}</p>
                    <p className="text-sm">{fields.filter(f=>g.permissions[f]).length} izin aktif</p>
                    {Object.entries(groups).map(([group,items])=>{
                        const active=items.filter(f=>g.permissions[f]);
                        return active.length ? <p key={group} className="text-sm">{group} · {active.map(f=>labels[f] ?? labels[f.replace(/^(patients|visum|archive)_/,'')]).join(', ')}</p> : null;
                    })}</div>
                <div className="flex gap-2"><Button variant="outline" onClick={()=>open(g)}>Edit</Button>
                    <Button variant="destructive" onClick={()=>{if(confirm('Cabut seluruh izin pengguna ini?'))router.post('/dashboard/forensic-access/'+g.user_id+'/delete');}}>Cabut</Button></div>
            </div>)}</CardContent></Card>
        <Dialog open={editing} onOpenChange={setEditing}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader><DialogTitle>Atur Izin Forensik</DialogTitle><DialogDescription>Pilih pengguna dan izin yang diperlukan.</DialogDescription></DialogHeader>
            <form className="space-y-4" onSubmit={e=>{e.preventDefault();form.post('/dashboard/forensic-access',{onSuccess:()=>setEditing(false)});}}>
                {!locked && <Input type="search" aria-label="Cari tenaga medis" placeholder="Cari nama atau divisi" value={search} onChange={e=>setSearch(e.target.value)} />}
                <label className="grid gap-1 text-sm">Pengguna<FormSelect disabled={locked} required className={nativeSelectClass()}
                    value={form.data.user_id} onValueChange={selectedValue=>selectUser(Number(selectedValue))}>
                    <option value={0}>Pilih pengguna</option>{people.filter(p=>p.id===form.data.user_id || [p.name,p.division].join(' ').toLowerCase().includes(search.trim().toLowerCase())).map(p=><option key={p.id} value={p.id}>{p.name} · {p.division}</option>)}</FormSelect></label>
                {Object.entries(groups).map(([group,items])=><fieldset key={group} className="border-border grid gap-2 rounded-lg border p-3 sm:grid-cols-2">
                    <legend className="px-1 text-sm font-semibold">{group==='Halaman' ? group :
                        <label className="flex items-center gap-2"><Checkbox checked={expanded.includes(group)} onCheckedChange={checked=>{
                            setExpanded(checked ? [...expanded,group] : expanded.filter(name=>name!==group));
                            if (!checked) form.setData('permissions',{...form.data.permissions,...Object.fromEntries(items.map(field=>[field,false]))});
                        }} />{group}</label>}</legend>
                    {(group==='Halaman' || expanded.includes(group)) && items.map(f=>{
                        const key=f.replace(/^(patients|visum|archive)_/,'');
                        return <label key={f} className="flex items-center gap-2 text-sm"><Checkbox  checked={!!form.data.permissions[f]}
                            onCheckedChange={e=>form.setData('permissions',{...form.data.permissions,[f]:e})} />{labels[f] ?? labels[key] ?? key}</label>;
                    })}</fieldset>)}
                {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing || !form.data.user_id || !fields.some(f=>form.data.permissions[f])}>Simpan Izin</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}
