import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Activity={action:string;actor:string|null;notes:string|null;date:string};
type Item={id:number;code:string|null;title:string;date:string|null;status:string|null;detail:string|null;notes:string|null;
    history:Activity[];
    extra:string|null;level:string|null;reference:string|null;linked:number|null;person:number|null;owner:number|null;related_label:string|null;person_label:string|null};
type Option={id:number;label:string;patient_id?:number|null};
type Props={items:Item[];kind:string;rights:{create:boolean;edit:boolean;delete:boolean};patients:Option[];visums:Option[];doctors:Option[];history_visible:boolean;search:string;from:string;to:string;default_period:boolean;page:number;total:number};
const titles:Record<string,string>={medical:'Private Medical Records',patients:'Private Patient Data',visum:'Visum Results',archive:'Forensic Archive'};
const statuses:Record<string,string[]>={patients:['draft','active','closed','archived'],visum:['draft','issued','revised','archived'],archive:['stored','sealed','released']};
const selectClass='border-border bg-background w-full rounded-lg border p-2';
const activityLabels:Record<string,string>={created:'Dibuat',viewed:'Dilihat',edited:'Diedit',deleted:'Dihapus'};
type MedicalResult = { id: number; record_code: string | null; patient_name: string | null; patient_citizen_id: string | null };
function PrivateMedicalSearch({ value, onChange }: { value: string; onChange: (id: string) => void }) {
    const [query, setQuery] = useState('');
    const [results, setResults] = useState<MedicalResult[]>([]);
    const [loading, setLoading] = useState(false);
    const [failed, setFailed] = useState(false);
    const input = useRef<HTMLInputElement>(null);
    useEffect(() => {
        input.current?.setCustomValidity(value ? '' : 'Pilih rekam medis dari hasil pencarian.');
    }, [value]);
    useEffect(() => {
        setResults([]);
        setFailed(false);
        if (value || query.trim().length < 2) { setLoading(false); return; }
        const controller = new AbortController();
        setLoading(true);
        const timer = setTimeout(async () => {
            try {
                const response = await fetch('/ajax/search_private_medical_records.php?q=' + encodeURIComponent(query.trim()), { signal: controller.signal, credentials: 'same-origin', cache: 'no-store' });
                if (!response.ok || response.redirected) throw new Error('Pencarian gagal');
                const rows: MedicalResult[] = await response.json();
                if (!controller.signal.aborted) setResults(Array.isArray(rows) ? rows : []);
            } catch {
                if (!controller.signal.aborted) setFailed(true);
            } finally {
                if (!controller.signal.aborted) setLoading(false);
            }
        }, 300);
        return () => { clearTimeout(timer); controller.abort(); };
    }, [query, value]);
    return <div className="space-y-2">
        <label className="grid gap-1 text-sm">Rekam Medis Private
            <Input ref={input} value={query} placeholder="Cari nama, Citizen ID, atau nomor rekam medis" required
                onChange={e => { setQuery(e.target.value); if (value) onChange(''); }} />
        </label>
        <div aria-live="polite" className="text-muted-foreground text-xs">
            {!value && query.trim().length >= 2 && (loading ? 'Mencari…' : failed ? 'Pencarian gagal. Coba lagi.' : !results.length ? 'Data tidak ditemukan.' : '')}
        </div>
        {!value && results.length > 0 && <div className="bg-popover max-h-56 overflow-y-auto rounded-lg border">
            {results.map(row => <Button variant="ghost" type="button" key={row.id} className="h-auto min-w-0 justify-start whitespace-normal p-0 hover:bg-muted block w-full border-b p-3 text-left text-sm last:border-0"
                onClick={() => { setQuery(`${row.record_code ?? 'MR-' + row.id} · ${row.patient_name ?? '—'}`); onChange(String(row.id)); }}>
                <span className="font-medium">{row.record_code ?? 'MR-' + row.id} · {row.patient_name ?? '—'}</span>
                <span className="text-muted-foreground block">{row.patient_citizen_id ?? '—'}</span>
            </Button>)}
        </div>}
    </div>;
}
export default function ForensicRecords({items,kind,rights,patients,visums,doctors,history_visible,search:initialSearch,from,to,default_period,page:currentPage,total}:Props) {
    const base='/dashboard/forensic/'+kind;
    const {status}=usePage<{status?:string}>().props;
    const [saving,setSaving]=useState(false);
    const [lookup,setLookup]=useState({linked:'',person:''});
    const [editing,setEditing]=useState<Item|'new'|null>(null);
    const [view,setView]=useState<Item|null>(null);
    const [statusItem,setStatusItem]=useState<Item|null>(null);
    const [newStatus,setNewStatus]=useState('');
    const blank={title:kind==='archive' ? '' : 'Visum',date:kind==='archive' ? '' : new Intl.DateTimeFormat('sv-SE',{timeZone:'Asia/Jakarta'}).format(new Date()),status:statuses[kind]?.[0] ?? 'draft',detail:'',notes:'',extra:'',
        level:kind==='patients' ? 'confidential' : '',linked:'',person:''};
    const form=useForm(blank);
    function open(r:Item|'new') {
        form.setData(r==='new' ? blank : {title:r.title,date:r.date ?? '',status:r.status ?? '',detail:r.detail ?? '',
            notes:r.notes ?? '',extra:r.extra ?? '',level:r.level ?? '',linked:r.linked?.toString() ?? '',person:r.person?.toString() ?? ''});
        setLookup({linked:'',person:''});form.clearErrors();setEditing(r);
    }
    function save() {
        if (!editing || saving) return;
        if (kind==='archive' && !form.data.linked && !form.data.person) {
            form.setError('linked','Pilih kasus atau hasil visum untuk arsip ini.');
            return;
        }
        form.clearErrors();
        setSaving(true);
        const data={...form.data,title:kind==='archive' ? form.data.title : form.data.title || 'Visum',date:form.data.date || null,detail:form.data.detail || null,
            notes:form.data.notes || null,extra:form.data.extra || null,level:form.data.level || null,
            linked:form.data.linked ? Number(form.data.linked) : null,person:form.data.person ? Number(form.data.person) : null};
        router.post(editing==='new' ? base : base+'/'+(editing as Item).id+'/update',data,{
            onFinish:()=>setSaving(false),onSuccess:()=>setEditing(null),onError:e=>form.setError(e as Record<string,string>)});
    }
    const field=(key:'title'|'date'|'detail'|'notes'|'extra'|'level',label:string,required=false,multiline=false,type='text')=>
        <label className="grid gap-1 text-sm">{label}{multiline ?
            <Textarea maxLength={10000} required={required} value={form.data[key]} onChange={e=>form.setData(key,e.target.value)} /> :
            <Input type={type} maxLength={type==='text' ? 180 : undefined} required={required} value={form.data[key]} onChange={e=>form.setData(key,e.target.value)} />}</label>;
    const options=(key:'linked'|'person',label:string,values:Option[],required=false)=>{
        const query=lookup[key].trim().toLowerCase();
        const matches=values.filter(v=>String(v.id)===form.data[key] || v.label.toLowerCase().includes(query));
        return <div className="grid gap-1 text-sm">
            <Input type="search" aria-label={'Cari '+label} placeholder={'Cari '+label} value={lookup[key]}
                onChange={e=>setLookup({...lookup,[key]:e.target.value})} />
            <label className="grid gap-1">{label}<FormSelect className={nativeSelectClass(selectClass)} required={required} value={form.data[key]}
                onValueChange={value=>{
                    if (kind==='archive' && key==='linked' && value && form.data.person &&
                        !visums.some(v=>v.id===Number(form.data.person) && v.patient_id===Number(value))) {
                        form.setData({...form.data,linked:value,person:''});
                        setLookup({...lookup,person:''});
                    } else form.setData(key,value);
                }}>
                <option value="">{required ? 'Pilih' : 'Tanpa '+label}</option>
                {matches.map(v=><option key={v.id} value={v.id}>{v.label}</option>)}
            </FormSelect></label>
            {!matches.length && <p className="text-muted-foreground">Tidak ada pilihan yang sesuai.</p>}
        </div>;
    };
    const choice=(key:'status'|'level',label:string,values:string[])=>
        <label className="grid gap-1 text-sm">{label}<FormSelect className={nativeSelectClass(selectClass)} value={form.data[key]} onValueChange={selectedValue => form.setData(key,selectedValue)}>
            {values.map(v=><option key={v}>{v}</option>)}</FormSelect></label>;
    const displayPage=currentPage;
    const pages=Math.max(1,Math.ceil(total/25));
    function changePage(next:number) {
        router.get(base,{search:initialSearch,page:next,...(from ? {from} : {}),...(to ? {to} : {})},{preserveScroll:true});
    }
    return <><Head title={titles[kind]} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">{titles[kind]}</h1>
            <p className="text-muted-foreground text-sm">Data forensik sesuai izin akses Anda.</p></div>
            {rights.create && (kind==='medical' ? <Button render={<Link href="/dashboard/forensic/medical-create" />}>Tambah Rekam Medis</Button> :
                <Button onClick={()=>open('new')}>Tambah Data</Button>)}</header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4">{kind==='medical' ? <>
            <form method="get" action={base} className="grid gap-3 sm:grid-cols-2 xl:grid-cols-[1fr_auto_auto_auto_auto] xl:items-end">
                <label className="grid gap-1 text-sm">Cari data<Input name="search" maxLength={100} defaultValue={initialSearch} placeholder="Nama, nomor rekam medis, dokter..." /></label>
                <label className="grid gap-1 text-sm">Dari tanggal<Input name="from" type="date" defaultValue={from} /></label>
                <label className="grid gap-1 text-sm">Sampai tanggal<Input name="to" type="date" defaultValue={to} /></label>
                <Button type="submit" variant="outline">Cari</Button><Button variant="ghost" render={<Link href={base} />}>Reset</Button>
            </form>
            <p className="text-muted-foreground text-sm">{default_period ? 'Menampilkan 7 hari terakhir.' : 'Hasil sesuai filter pencarian.'}</p>
            </> : <form method="get" action={base} className="flex flex-wrap gap-2">
                <Input className="max-w-sm" name="search" maxLength={100} defaultValue={initialSearch} placeholder="Cari kode, nama, status, atau catatan" />
                <Button type="submit" variant="outline">Cari</Button><Button variant="ghost" render={<Link href={base} />}>Reset</Button>
            </form>}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {(kind==='visum' ? ['Kode','Kasus','Dokter','Temuan','Status','Aksi'] : kind==='medical' ? ['Kode','Pasien','Tanggal','Operasi','Dokter','Aksi'] : ['Kode','Nama / Judul','Tanggal','Keterangan','Status','Aksi']).map(h=><TableHead key={h} className="border-border whitespace-nowrap border-b p-2">{h}</TableHead>)}
            </TableRow></TableHeader><TableBody>{items.map(i=><TableRow key={i.id} className="border-border border-b">
                <TableCell className="whitespace-nowrap p-2">{i.code ?? '—'}</TableCell>{kind==='visum' ? <>
                    <TableCell className="p-2"><div className="font-medium">{i.related_label}</div><div>{i.title} · {i.date}</div></TableCell>
                    <TableCell className="p-2"><div className="font-medium">{i.person_label ?? '—'}</div><div className="text-muted-foreground">{i.detail}</div></TableCell>
                    <TableCell className="whitespace-pre-wrap p-2">{i.notes ?? '—'}</TableCell>
                </> : <><TableCell className="p-2">{i.title}<div className="text-muted-foreground">{kind==='medical' ? i.extra : i.reference ?? i.related_label}</div></TableCell><TableCell className="whitespace-nowrap p-2">{i.date ?? '—'}</TableCell>
                <TableCell className="p-2">{i.detail ?? '—'}</TableCell></>}<TableCell className="p-2">{kind==='medical' && (i.person_label ?? '—')}{i.status && <Badge variant="secondary">{i.status}</Badge>}</TableCell>
                <TableCell className="p-2"><div className="flex gap-1">{kind==='medical' ?
                    <Button variant="outline" size="sm" render={<Link href={base+'/'+i.id} />}>Detail</Button> :
                    <Button variant="outline" size="sm" onClick={()=>setView(i)}>Detail</Button>}
                    {rights.edit && (kind==='medical' ? <Button variant="outline" size="sm" render={<Link href={`/dashboard/forensic/medical-records/${i.id}/edit`} />}>Edit</Button> : <Button variant="outline" size="sm" onClick={()=>open(i)}>Edit</Button>)}
                    {rights.edit && kind!=='medical' && <Button variant="outline" size="sm" onClick={()=>{setStatusItem(i);setNewStatus(i.status ?? statuses[kind][0]);}}>Status</Button>}
                    {rights.delete && <Button variant="destructive" size="sm" onClick={()=>{if(confirm('Hapus data ini?'))router.post(kind==='medical' ? `/dashboard/forensic/medical-records/${i.id}/delete` : base+'/'+i.id+'/delete');}}>Hapus</Button>}
                </div></TableCell></TableRow>)}</TableBody></Table></div>
            <div className="flex items-center gap-3"><Button variant="outline" disabled={displayPage<=1} onClick={()=>changePage(displayPage-1)}>Sebelumnya</Button>
                <span>{displayPage} / {pages}</span>
                <Button variant="outline" disabled={displayPage>=pages} onClick={()=>changePage(displayPage+1)}>Berikutnya</Button></div>
        </CardContent></Card>
        <Dialog open={!!view} onOpenChange={o=>{if(!o)setView(null);}}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader><DialogTitle>{view?.title}</DialogTitle><DialogDescription>{view?.code}</DialogDescription></DialogHeader>
            {view && <dl className="space-y-3">{[['Tanggal',view.date],['Kode Kasus',view.related_label],['Dokter / Visum',view.person_label],['Status',view.status],[kind==='patients' ? 'Jenis kasus' : kind==='visum' ? 'Pihak pemohon' : 'Jenis dokumen',view.detail],['Referensi',view.reference],
                [kind==='visum' ? 'Ringkasan temuan' : 'Catatan',view.notes],[kind==='visum' ? 'Kesimpulan' : 'Lokasi kejadian',view.extra],[kind==='visum' ? 'Rekomendasi' : 'Kerahasiaan',view.level]].filter(([,v])=>v).map(([k,v])=>
                <div key={k}><dt className="text-muted-foreground text-sm">{k}</dt><dd className="whitespace-pre-wrap">{v}</dd></div>)}</dl>}
            {view && history_visible && <section className="border-t pt-3">
                <h3 className="font-semibold">History / Log Aktivitas</h3>
                {view.history.length ? <ul className="mt-2 space-y-2">{view.history.map((entry,index)=><li key={index} className="rounded-lg border p-3 text-sm">
                    <p className="font-medium">{activityLabels[entry.action] ?? entry.action}</p>
                    <p className="text-muted-foreground">{entry.actor ?? '—'} · {entry.date}</p>
                    {entry.notes && <p>{entry.notes}</p>}
                </li>)}</ul> : <p className="text-muted-foreground mt-2 text-sm">Belum ada aktivitas tercatat.</p>}
            </section>}
        </DialogContent></Dialog>
        <Dialog open={!!statusItem} onOpenChange={o=>{if(!o)setStatusItem(null);}}><DialogContent className="sm:max-w-sm">
            <DialogHeader><DialogTitle>Ubah Status</DialogTitle><DialogDescription>{statusItem?.code}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(statusItem)router.post(`${base}/${statusItem.id}/status`,{status:newStatus},{onSuccess:()=>setStatusItem(null)});}}>
                <label className="grid gap-1 text-sm">Status<FormSelect className={nativeSelectClass(selectClass)} value={newStatus} onValueChange={selectedValue => setNewStatus(selectedValue)}>
                    {(statuses[kind] ?? []).map(value=><option key={value}>{value}</option>)}
                </FormSelect></label>
                <DialogFooter><Button type="submit">Simpan Status</Button></DialogFooter>
            </form>
        </DialogContent></Dialog>
        <Dialog open={!!editing} onOpenChange={o=>{if(!o && !saving)setEditing(null);}}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader><DialogTitle>{editing==='new' ? 'Tambah Data' : 'Edit Data'}</DialogTitle><DialogDescription>{titles[kind]}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();save();}}>
                {kind==='patients' && editing==='new' && <PrivateMedicalSearch value={form.data.linked} onChange={id=>form.setData('linked',id)} />}
                {kind==='archive' && <>{field('title','Judul Arsip',true)}{options('linked','Pasien Private',patients)}{options('person','Visum',visums.filter(v=>!form.data.linked || v.patient_id===Number(form.data.linked)))}</>}
                {kind==='visum' && <>{options('linked','Pasien Private',patients,true)}{options('person','Dokter',doctors,true)}</>}
                {field('detail',kind==='patients' ? 'Jenis Kasus' : kind==='visum' ? 'Pihak Pemohon' : 'Jenis Dokumen',true)}
                {field('date',kind==='archive' ? 'Retensi Sampai' : kind==='patients' ? 'Tanggal Kejadian' : 'Tanggal Pemeriksaan',kind!=='archive',false,'date')}
                {kind==='patients' && <>{field('extra','Lokasi Kejadian',true)}{choice('level','Kerahasiaan',['restricted','confidential','sealed'])}</>}
                {kind==='visum' && <>{field('extra','Kesimpulan',false,true)}{field('level','Rekomendasi',false,true)}</>}
                {field('notes',kind==='visum' ? 'Ringkasan Temuan' : 'Catatan',kind==='visum',true)}
                {choice('status','Status',statuses[kind] ?? [])}
                {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={saving}>{saving ? 'Menyimpan…' : 'Simpan'}</Button></DialogFooter></form>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
