import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Medic = { id: number; name: string; position: string | null; pharmacy: boolean; assignment: number | null; status: string | null; start: string | null };
type Assignment = { id: number; code: string; status: string; members: string; location: string | null; coordinate: string | null; coordination: string | null; note: string | null; start: string; end: string | null; cleared_by: string | null; seconds: number };
type Props = { unit: string; can_choose_unit: boolean; can_delete: boolean; roster: Medic[]; candidates: Medic[]; supervisor_names: string[]; can_manage: boolean; is_supervisor: boolean; active: Assignment[]; history: Assignment[]; range: string; from: string | null; to: string | null };
const statuses: Record<string,string> = { respon_lapangan:'Respon Lapangan', bantu_igd:'Bantu IGD', standby:'Standby',standby_resepsionis:'Standby Resepsionis',off_duty:'10-7 / Istirahat', rapat:'Rapat', kunjungan:'Kunjungan', istirahat:'Istirahat', lainnya:'Lainnya', field:'Respon Lapangan', emergency:'Bantu IGD', meeting:'Rapat', visit:'Kunjungan', rest:'Istirahat', other:'Lainnya' };
function elapsed(seconds:number) {
    return seconds < 60 ? `${seconds} detik` : `${Math.floor(seconds/3600)}j ${Math.floor(seconds%3600/60)}m`;
}
function info(a:Assignment) {
    return [a.location,a.coordinate,a.coordination,a.note].filter(Boolean).join(' · ');
}
function useAssignments(items:Assignment[], history:boolean) {
    return useSearchableTable(items,{
        Kode:a=>a.code, Status:a=>statuses[a.status] ?? a.status, Anggota:a=>a.members, Info:info,
        Mulai:a=>a.start, Selesai:a=>a.end, Durasi:a=>a.seconds, 'Di-clear Oleh':a=>a.cleared_by,
    }, 'Cari tugas atau anggota', a=>[elapsed(a.seconds)], {key:history?'Selesai':'Mulai',descending:true});
}
export default function Dispatcher({ unit, can_choose_unit, can_delete, roster, candidates, supervisor_names, can_manage, is_supervisor, active: tasks, history, range, from, to }: Props) {
    const candidatesView = useSearchableTable(candidates,{Nama:m=>m.name,Jabatan:m=>m.position},'Cari medis');
    const current = useAssignments(tasks,false);
    const past = useAssignments(history,true);
    const byId = new Map(tasks.map(t=>[t.id,t]));
    const board = useSearchableTable(roster.map(m=>{
        const task = byId.get(m.assignment ?? -1);
        return {...m, detail:task ? info(task) : '', seconds:task?.seconds,
            partners:roster.filter(other=>m.assignment && other.assignment===m.assignment && other.id!==m.id).map(other=>other.name).join(', '),
            label:m.pharmacy ? 'Jaga Farmasi' : m.status ? statuses[m.status] ?? m.status : 'Tersedia'};
    }),{Nama:m=>m.name,Jabatan:m=>m.position,Status:m=>m.label,Sejak:m=>m.start,Durasi:m=>m.seconds,
        'Rekan bertugas':m=>m.partners, Info:m=>m.detail},'Cari medis, status atau lokasi',undefined,null,25);
    const [assigning,setAssigning] = useState(false);
    const [medicSearch,setMedicSearch] = useState('');
    const [dateRange,setDateRange] = useState(range);
    const [first,setFirst] = useState(from ?? '');
    const [last,setLast] = useState(to ?? '');
    const [adding,setAdding] = useState(false);
    const form = useForm({ medics:[] as number[],status:'standby_resepsionis',location:'',coordinate:'',custom_label:'',coordination:'',note:'' });
    const { status, errors } = usePage<{status?:string;errors:Record<string,string>}>().props;
    const chosen = roster.filter(m=>form.data.medics.includes(m.id));
    const affected = tasks.filter(t=>chosen.some(m=>m.assignment===t.id));
    const feedback = Object.values(errors ?? {}).map((message,i)=><p key={i} role="alert" className="text-destructive">{message}</p>);
    const base = '/dashboard/dispatcher';
    const endpoint = (action: string) => base + '/' + action + '?unit=' + unit;
    const active = roster.filter(m => m.assignment && !m.pharmacy).length;
    const pharmacy = roster.filter(m => m.pharmacy).length;
    function changeRoster(id:number, action:'add'|'remove') {
        router.post(endpoint('roster'),{medic:id,action},{onSuccess:() => { setAdding(false); candidatesView.reset(); }});
    }
    function openAssignment(ids: number[] = []) {
        form.setData({medics:ids,status:'standby_resepsionis',location:'',coordinate:'',custom_label:'',coordination:'',note:''});
        form.clearErrors(); setMedicSearch(''); setAssigning(true);
    }
    function toggleMedic(id: number) {
        form.setData('medics', form.data.medics.includes(id) ? form.data.medics.filter(v => v !== id) : [...form.data.medics,id]);
    }
    function assignmentTable(isHistory: boolean) {
        const view = isHistory ? past : current;
        return <div className="min-w-0">{view.controls}<Table className="w-full text-left text-sm">
            <TableHeader className="text-muted-foreground"><TableRow>{['Kode','Status','Anggota','Info','Mulai',...(isHistory ? ['Selesai','Durasi','Di-clear Oleh'] : ['Durasi']),'Aksi'].map(view.heading)}</TableRow></TableHeader>
            <TableBody>{view.rows.map(a => <TableRow key={a.id} className="border-border border-t">
                <TableCell className="whitespace-nowrap p-2">{a.code}</TableCell><TableCell className="p-2"><Badge variant="secondary">{statuses[a.status] ?? a.status}</Badge></TableCell>
                <TableCell className="min-w-40 p-2">{a.members}</TableCell><TableCell className="min-w-32 p-2">{info(a) || '—'}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{a.start}</TableCell>{isHistory && <TableCell className="whitespace-nowrap p-2">{a.end ?? '—'}</TableCell>}
                <TableCell className="whitespace-nowrap p-2">{elapsed(a.seconds)}</TableCell>
                {isHistory && <TableCell className="p-2">{a.cleared_by ?? '—'}</TableCell>}
                <TableCell className="p-2">{!isHistory && is_supervisor && <Button variant="outline" onClick={() => {
                    if (confirm('Selesaikan tugas ini?')) router.post(endpoint('clear'),{id:a.id});
                }}>Selesaikan</Button>}
                    {isHistory && can_delete && <Button variant="destructive" onClick={() => {
                        if (confirm('Hapus riwayat dispatcher ini secara permanen?')) router.post(endpoint(a.id+'/delete'));
                    }}>Hapus</Button>}</TableCell>
            </TableRow>)}</TableBody>
        </Table>{!view.filtered.length && <p className="text-muted-foreground p-3">Tidak ada tugas.</p>}</div>;
    }
    return <><Head title="Dispatcher" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Dispatcher</h1><p className="text-muted-foreground text-sm">Papan koordinasi status dan respons medis unit.</p></header>
        {can_choose_unit && <label className="grid w-fit gap-1 text-sm">Unit
            <FormSelect className={nativeSelectClass()} value={unit} onValueChange={selectedValue => router.get(base,{unit:selectedValue,range,...(range==='custom'?{from,to}:{})})}>
                <option value="roxwood">Roxwood</option><option value="alta">Alta</option>
            </FormSelect></label>}
        {!adding && !assigning && feedback}
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{[
            ['Medis di Roster',roster.length],['Tersedia',roster.filter(m => !m.pharmacy && !m.assignment).length],['Sedang Bertugas',active],['Jaga Farmasi',pharmacy],['Respon Lapangan Aktif',tasks.filter(t => t.status === 'Respon Lapangan' || t.status === 'respon_lapangan' || t.status === 'field').length],
        ].map(([label,value]) => <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}</div>
        <Card><CardContent className="flex flex-wrap items-center gap-3"><div className="grow"><h2 className="font-semibold">Penanggung Jawab Dispatcher</h2>
            <p className="text-muted-foreground text-sm">{supervisor_names.join(', ') || 'Belum ada penanggung jawab aktif.'}</p></div>
            {can_manage && <Button variant="outline" onClick={() => router.post(endpoint('supervisor'))}>
                {is_supervisor ? 'Lepaskan Tanggung Jawab' : 'Jadi Penanggung Jawab'}</Button>}
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><div className="flex flex-wrap items-center justify-between gap-2"><h2 className="font-semibold">Papan Status Medis</h2>
            {is_supervisor && <div className="flex flex-wrap gap-2"><Button variant="outline" onClick={() => {
                if (confirm('Generate pembagian tugas untuk medis yang tersedia?')) router.post(endpoint('generate'));
            }}>Generate Status</Button><Button variant="outline" onClick={() => openAssignment()}>Beri Tugas</Button><Button onClick={() => setAdding(true)}>Tambah Medis</Button></div>}</div>
            {board.controls}{board.sortControls}
            {board.rows.map(m => <div className="border-border flex flex-wrap items-center gap-2 rounded-xl border p-3" key={m.id}>
                <div className="grow"><p className="font-medium">{m.name}</p><p className="text-muted-foreground text-sm">{m.position ?? '—'} · {m.start ?? '—'}</p>
                    <p className="text-sm">{m.detail} {m.seconds != null && elapsed(m.seconds)}</p>
                    {m.partners && <p className="text-muted-foreground text-sm">Rekan bertugas: {m.partners}</p>}</div>
                <Badge variant="secondary">{m.label}</Badge>
                {is_supervisor && <>{m.pharmacy ? null : m.assignment ? <><Button variant="outline" onClick={() => {
                    openAssignment(roster.filter(member => member.assignment === m.assignment && !member.pharmacy).map(member => member.id));
                }}>Ubah Status</Button><Button variant="outline" onClick={() => {
                    if (confirm('Selesaikan tugas ini?')) router.post(endpoint('clear'),{id:m.assignment});
                }}>Selesaikan</Button></> : <Button variant="outline" onClick={() => {
                    openAssignment([m.id]);
                }}>Beri Tugas</Button>}
                    <Button variant="outline" onClick={() => { if (confirm('Hapus medis dari roster dan selesaikan tugas aktifnya?')) changeRoster(m.id,'remove'); }}>Hapus Roster</Button></>}
            </div>)}
            {!board.filtered.length && <p className="text-muted-foreground">Tidak ada medis yang cocok.</p>}
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Tugas / Respons Aktif</h2>{assignmentTable(false)}</CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Riwayat Tugas</h2>
            <form className="flex flex-wrap items-center gap-2" onSubmit={e => { e.preventDefault(); router.get(base,{unit,range:dateRange,...(dateRange === 'custom' ? {from:first,to:last} : {})},{preserveState:true}); }}>
                <FormSelect className={nativeSelectClass()} value={dateRange} onValueChange={selectedValue => setDateRange(selectedValue)}>
                    {Object.entries({today:'Hari Ini',yesterday:'Kemarin',last7:'7 Hari Terakhir',week1:'3 Minggu Lalu',week2:'2 Minggu Lalu',week3:'Minggu Lalu',week4:'Minggu Ini',month1:'Bulan Ini',custom:'Custom'}).map(([k,v]) => <option key={k} value={k}>{v}</option>)}
                </FormSelect>{dateRange === 'custom' && <><Input type="date" required value={first} onChange={e => setFirst(e.target.value)} /><Input type="date" required min={first} value={last} onChange={e => setLast(e.target.value)} /></>}
                <Button type="submit" variant="outline">Terapkan</Button>
            </form>{assignmentTable(true)}
        </CardContent></Card>
        <Dialog open={adding} onOpenChange={setAdding}><DialogContent className="max-h-[85vh] overflow-y-auto">
            <DialogHeader><DialogTitle>Tambah Medis</DialogTitle><DialogDescription>Pilih medis aktif untuk roster.</DialogDescription></DialogHeader>
            {feedback}{candidatesView.controls}
            {candidatesView.rows.map(m =>
                <Button variant="outline" key={m.id} onClick={() => changeRoster(m.id,'add')}>{m.name} · {m.position}</Button>)}
        </DialogContent></Dialog>
        <Dialog open={assigning} onOpenChange={setAssigning}><DialogContent className="max-h-[85vh] overflow-y-auto">
            <DialogHeader><DialogTitle>Beri Tugas</DialogTitle><DialogDescription>Pilih satu atau beberapa medis yang tersedia.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.transform(data=>({...data,
                location:data.status==='respon_lapangan'?data.location:'',
                coordinate:data.status==='respon_lapangan'?data.coordinate:'',
                custom_label:data.status==='lainnya'?data.custom_label:'',
            })); form.post(endpoint('assign'),{onSuccess:() => setAssigning(false)}); }}>
                <label className="grid gap-1 text-sm">Cari Medis<Input value={medicSearch} onChange={e => setMedicSearch(e.target.value)} /></label>
                <div className="flex flex-wrap gap-2">{chosen.map(m=><Button key={m.id} variant="outline" type="button" onClick={()=>toggleMedic(m.id)}>{m.name} ×</Button>)}</div>
                {affected.map(t=><p key={t.id} className="text-sm" role="status">Menyimpan akan menyelesaikan tugas {t.code} untuk seluruh anggota ({t.members}).</p>)}
                <div className="max-h-48 space-y-2 overflow-y-auto">{roster.filter(m => !m.pharmacy && m.name.toLowerCase().includes(medicSearch.toLowerCase())).map(m =>
                    <label className="flex items-center gap-2 text-sm" key={m.id}><Checkbox  checked={form.data.medics.includes(m.id)} onCheckedChange={() => toggleMedic(m.id)} />{m.name}</label>)}</div>
                <label className="grid gap-1 text-sm">Status<FormSelect className={nativeSelectClass()} value={form.data.status} onValueChange={selectedValue => form.setData('status',selectedValue)}>
                    {['respon_lapangan','bantu_igd','standby_resepsionis','rapat','kunjungan','off_duty','lainnya'].map(k => <option key={k} value={k}>{statuses[k]}</option>)}</FormSelect></label>
                {form.data.status === 'respon_lapangan' && <><label className="grid gap-1 text-sm">Nama Lokasi<Input maxLength={150} value={form.data.location} onChange={e => form.setData('location',e.target.value)} /></label>
                    <label className="grid gap-1 text-sm">Koordinat<Input required maxLength={100} value={form.data.coordinate} onChange={e => form.setData('coordinate',e.target.value)} /></label></>}
                {form.data.status === 'lainnya' && <label className="grid gap-1 text-sm">Nama Status<Input required maxLength={100} value={form.data.custom_label} onChange={e => form.setData('custom_label',e.target.value)} /></label>}
                <label className="grid gap-1 text-sm">Koordinasi<Textarea maxLength={2000} value={form.data.coordination} onChange={e => form.setData('coordination',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={2000} value={form.data.note} onChange={e => form.setData('note',e.target.value)} /></label>
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing || !chosen.length || chosen.length>100}>Simpan Tugas</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}
