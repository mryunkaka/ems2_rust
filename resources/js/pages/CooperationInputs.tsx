import { useSearchableTable } from '@/components/table-pagination';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { IdentityPhotoField } from '@/components/identity-photo-field';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Setting = { id:number; name:string; period:string; active:boolean; mode:string; scope:string; notes:string; quota:string; members:number; bandage:number; ifaks:number; painkiller:number; total:number };
type Row = { id:number; code:string; date:string; institution:string; period:string; mode:string; scope:string; quota:string; actor:string | null;
    medicine:string; total:number; status:string; notes:string | null; document:boolean; document_reference:boolean; paid_by:string | null; paid_at:string | null };
type Props = { settings:Setting[]; inputs:Row[]; range:string; from:string; to:string; institution:number | null; can_pay:boolean; can_delete:boolean; can_export:boolean };
const periods:Record<string,string> = {daily:'Per Hari',weekly:'Per Minggu',monthly:'Per Bulan'};
const money = (n:number) => '$'+n.toLocaleString('id-ID');
const localTime = () => new Date(Date.now()+7*3600000).toISOString().slice(0,16);

export default function CooperationInputs({settings,inputs,range,from,to,institution,can_pay,can_delete,can_export}:Props) {
    const view = useSearchableTable(inputs,{
        Kode:r=>r.code,'Tanggal & Jam':r=>r.date,Instansi:r=>r.institution,'Setting Instansi':r=>periods[r.period],
        'Kuota Periode':r=>r.quota,'Input Oleh':r=>r.actor,'Obat Regulasi':r=>r.total,Status:r=>r.status,Catatan:r=>r.notes,
    }, 'Cari kode, instansi, obat, atau petugas',r=>[r.medicine,r.paid_by,r.mode,r.scope,
        ({pending:'Pending',review:'Verifikasi',active:'Aktif',paid:'Sudah Bayar',archived:'Arsip'} as Record<string,string>)[r.status]],
        {key:'Tanggal & Jam',descending:true});
    const [period,setPeriod] = useState(range);
    const [start,setStart] = useState(from);
    const [end,setEnd] = useState(to);
    const [filter,setFilter] = useState(institution?.toString() ?? '');
    const [open,setOpen] = useState(false);
    const [fileKey,setFileKey] = useState(0);
    const form = useForm({cooperation_id:0,document_at:localTime(),notes:'',kta_file:null as File | null});
    const selected = settings.find(s => s.id === form.data.cooperation_id);
    const {status} = usePage<{status?:string}>().props;
    const base = '/dashboard/cooperation-inputs';
    const exportParams = new URLSearchParams({range, ...(range === 'custom' ? {from,to} : {}),
        ...(institution ? {cooperation_id:String(institution)} : {})});
    function changeStatus(id:number,status:string) {
        if (confirm('Perbarui status input ini?')) router.post(base+'/'+id+'/status',{status});
    }
    return <><Head title="Cooperation Inputs" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Cooperation Inputs</h1>
            <p className="text-muted-foreground text-sm">Pencatatan dokumen kerja sama instansi.</p></div><Button onClick={() => {
                form.reset(); form.setData({cooperation_id:0,document_at:localTime(),notes:'',kta_file:null}); form.clearErrors(); setFileKey(k => k+1); setOpen(true);
            }}>Input Kerja Sama</Button></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{[['Total Input',inputs.length],['Pending',inputs.filter(r => r.status === 'pending').length],
            ['Verifikasi',inputs.filter(r => r.status === 'review').length],['Sudah Bayar',inputs.filter(r => r.status === 'paid').length]].map(([label,n]) =>
            <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{n}</p></CardContent></Card>)}</div>
        <Card><CardContent><form className="flex flex-wrap items-end gap-3" onSubmit={e => {
            e.preventDefault(); router.get(base,{range:period,...(period === 'custom' ? {from:start,to:end} : {}),...(filter ? {cooperation_id:filter} : {})});
        }}><label className="grid gap-1 text-sm">Rentang<Select value={period} onValueChange={value => { if (value) setPeriod(value); }}>
            <SelectTrigger aria-label="Rentang" className="w-full"><SelectValue /></SelectTrigger><SelectContent>
            {Object.entries({today:'Hari Ini',yesterday:'Kemarin',last7:'7 Hari Terakhir',week1:'3 Minggu Lalu',week2:'2 Minggu Lalu',week3:'Minggu Lalu',week4:'Minggu Ini',[period === 'month' ? 'month' : 'month1']:'Bulan Ini',custom:'Custom'}).map(([k,v]) =>
                <SelectItem key={k} value={k}>{v}</SelectItem>)}</SelectContent></Select></label>
            {period === 'custom' && <><label className="grid gap-1 text-sm">Tanggal Awal<Input required type="date" value={start} onChange={e => setStart(e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tanggal Akhir<Input required type="date" min={start} value={end} onChange={e => setEnd(e.target.value)} /></label></>}
            <label className="grid gap-1 text-sm">Instansi<Select value={filter} onValueChange={value => setFilter(value ?? '')}>
                <SelectTrigger aria-label="Instansi" className="w-full"><SelectValue /></SelectTrigger>
                <SelectContent><SelectItem value="">Semua Instansi</SelectItem>
                    {settings.map(s => <SelectItem key={s.id} value={String(s.id)}>{s.name}</SelectItem>)}
                </SelectContent></Select></label>
            <Button type="submit">Terapkan</Button></form><p className="text-muted-foreground mt-2 text-sm">{from} – {to}</p></CardContent></Card>
        <Card><CardContent className="space-y-3"><div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="font-semibold">Daftar Input Kerja Sama</h2>
            {can_export && <Button variant="outline" render={<a href={base+'/export?'+exportParams.toString()} />}>Export Excel</Button>}
            </div>
            {view.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="text-muted-foreground"><TableRow>
                {['Kode','Tanggal & Jam','Instansi','Setting Instansi','Kuota Periode','Input Oleh','Obat Regulasi','KTA','Status','Catatan','Aksi'].map(view.heading)}</TableRow></TableHeader>
                <TableBody>{view.rows.map(r => <TableRow className="border-border border-t" key={r.id}>
                    <TableCell className="p-2">{r.code}</TableCell><TableCell className="whitespace-nowrap p-2">{r.date}</TableCell><TableCell className="p-2">{r.institution}</TableCell>
                    <TableCell className="p-2">{r.institution}<br />{periods[r.period] ?? r.period}<br /><span className="text-muted-foreground">{r.mode === 'per_member_auto' ? 'Otomatis × Anggota' : 'Manual Hitung'}</span></TableCell>
                    <TableCell className="p-2">{r.scope === 'per_institution' ? 'Per Instansi' : 'Per Orang'}<br />{r.quota}</TableCell><TableCell className="p-2">{r.actor ?? '—'}</TableCell>
                    <TableCell className="whitespace-pre-line p-2">{r.medicine}<br />Total: {money(r.total)}</TableCell><TableCell className="p-2">{r.document ? <a className="text-primary underline" href={base+'/'+r.id+'/document'} target="_blank" rel="noreferrer">Lihat KTA</a> : r.document_reference ? <span className="text-muted-foreground">KTA belum tersedia</span> : '—'}</TableCell>
                    <TableCell className="p-2"><Badge variant="secondary">{{pending:'PENDING',review:'VERIFIKASI',active:'AKTIF',paid:'SUDAH BAYAR',archived:'ARSIP'}[r.status] ?? r.status}</Badge>
                        {r.status === 'paid' && r.paid_by && <p className="text-muted-foreground mt-1 text-xs">Paid by: {r.paid_by}{r.paid_at && <><br />{r.paid_at}</>}</p>}</TableCell>
                    <TableCell className="p-2">{r.notes ?? '—'}</TableCell><TableCell className="space-y-1 p-2">
                        {r.status === 'pending' && <Button variant="outline" onClick={() => changeStatus(r.id,'review')}>Verifikasi</Button>}
                        {can_pay && (r.status === 'pending' || r.status === 'review') && <Button variant="outline" onClick={() => changeStatus(r.id,'paid')}>Tandai Sudah Bayar</Button>}
                        {can_delete && <Button variant="destructive" onClick={() => { if (confirm('Hapus input kerja sama ini?')) router.post(base+'/'+r.id+'/delete'); }}>Hapus</Button>}
                    </TableCell></TableRow>)}</TableBody></Table></div>{!view.total && <p className="text-muted-foreground">Belum ada input pada rentang ini.</p>}
        </CardContent></Card>
        <Dialog open={open} onOpenChange={setOpen}><DialogContent className="max-h-[85vh] overflow-y-auto">
            <DialogHeader><DialogTitle>Input Kerja Sama</DialogTitle><DialogDescription>Pilih setting instansi dan unggah KTA.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); if (!selected?.active || form.processing) return; form.post(base,{forceFormData:true,onSuccess:() => setOpen(false)}); }}>
                <label className="grid gap-1 text-sm">Setting Instansi<Select required value={form.data.cooperation_id ? String(form.data.cooperation_id) : null}
                    onValueChange={value => form.setData('cooperation_id', Number(value))}>
                    <SelectTrigger className="w-full" aria-label="Setting Instansi"><SelectValue placeholder="Pilih setting" /></SelectTrigger>
                    <SelectContent>{settings.filter(s => s.active).map(s => <SelectItem key={s.id} value={String(s.id)}>{s.name}</SelectItem>)}</SelectContent>
                </Select></label>
                {selected && <div className="border-border space-y-1 rounded-lg border p-3 text-sm"><p>{periods[selected.period]} · {selected.mode === 'per_member_auto' ? 'Otomatis x Anggota' : 'Manual Hitung'}</p>
                    <p>{selected.scope==='per_institution'?'Per instansi':'Per orang'} · Kuota {selected.quota} · {selected.members} anggota aktif</p>
                    {selected.notes && <p className="text-muted-foreground whitespace-pre-wrap">{selected.notes}</p>}
                    <p>Bandage {selected.bandage} · IFAKS {selected.ifaks} · Painkiller {selected.painkiller}</p>
                    <p className="font-medium">Total regulasi gratis {money(selected.total)}</p></div>}
                <div className="grid gap-3 sm:grid-cols-2">
                    <label className="grid gap-1 text-sm">Tanggal dokumen<Input required type="date" value={form.data.document_at.split('T')[0]}
                        onChange={e=>form.setData('document_at',e.target.value+'T'+form.data.document_at.split('T')[1])} /></label>
                    <label className="grid gap-1 text-sm">Jam dokumen (WIB)<Input required type="time" value={form.data.document_at.split('T')[1]}
                        onChange={e=>form.setData('document_at',form.data.document_at.split('T')[0]+'T'+e.target.value)} /></label>
                </div>
                <label className="grid gap-1 text-sm">Catatan<Textarea maxLength={1000} value={form.data.notes} onChange={e => form.setData('notes',e.target.value)} /></label>
                <IdentityPhotoField key={fileKey} label="Upload KTA" image={form.data.kta_file} required disabled={form.processing}
                    onChange={file => form.setData('kta_file', file)} />
                {form.data.kta_file && <p className="text-muted-foreground break-all text-xs">{form.data.kta_file.name} · {(form.data.kta_file.size/1024).toFixed(1)} KB</p>}
                {Object.values(form.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing || !selected?.active}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}
