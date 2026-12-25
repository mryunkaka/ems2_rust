import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AttachmentPreview } from '@/components/attachment-preview';
import { LetterAttachmentRestore } from '@/components/letter-attachment-restore';
import { AppShell } from '@/components/app-shell/app-shell';
import { LetterCodeInput } from '@/components/letter-code-input';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type RecordItem={id:number;owner:string;code:string|null;title:string;category:string|null;reference:string|null;counterpart:string|null;
    date:string|null;time:string|null;status:string|null;notes:string|null;extra:string|null;scope:string|null;person:number|null};
type Attachment={id:number;record_id:number;name:string;available:boolean};
type Props={records:RecordItem[];kind:string;division:string;people:{id:number;name:string}[];attachments:Attachment[];can_restore:boolean};
const config:Record<string,{title:string;titleLabel:string;category?:string;categories?:string[];statuses:string[];scope?:string;scopes?:string[];extra?:string;counterpart?:string}>={
    files:{title:'Division File Registry',titleLabel:'Judul File',category:'Jenis File',categories:['proposal','cooperation','contract','report','other'],
        statuses:['draft','review','active','archived'],counterpart:'Pihak Terkait'},
    visits:{title:'Division Visit Agenda',titleLabel:'Nama Tamu',statuses:['scheduled','ongoing','completed','cancelled'],
        scope:'Lokasi',counterpart:'Asal Tamu',extra:'Tujuan Kunjungan'},
    coordination:{title:'Internal Coordination',titleLabel:'Judul Koordinasi',statuses:['draft','scheduled','done','cancelled'],
        scope:'Divisi Tujuan',scopes:['All Divisi','All Divisi Manajemen','Medis','Executive','Secretary','Human Capital','Disciplinary Committee','Human Resource','General Affair','Medical Affair','Forensic'],extra:'Tindak Lanjut'},
    confidential:{title:'Confidential Letters',titleLabel:'Subjek',category:'Arah Surat',categories:['incoming','outgoing'],
        statuses:['logged','sealed','distributed','archived'],scope:'Tingkat Kerahasiaan',scopes:['confidential','secret','top_secret'],counterpart:'Pihak Terkait'},
};
const selectClass='border-border bg-background w-full rounded-lg border p-2';
export default function SecretaryRecords({records,kind,division,people,attachments,can_restore}:Props) {
    const c=config[kind];
    const base='/dashboard/secretary/'+kind;
    const {status}=usePage<{status?:string}>().props;
    const [saving,setSaving]=useState(false);
    const [personSearch,setPersonSearch]=useState('');
    const peopleById=new Map(people.map(p=>[p.id,p.name]));
    const view=useSearchableTable(records,{
        Nomor:r=>r.code,'Judul / Nama':r=>r.title,Divisi:r=>r.owner,Tanggal:r=>[r.date,r.time].join(' '),
        Status:r=>r.status,Referensi:r=>r.reference,Keterangan:r=>r.counterpart ?? r.scope,
    },'Cari nomor, judul, pihak terkait, PIC, atau catatan',r=>[r.category,r.extra,r.scope,r.notes,peopleById.get(r.person ?? 0)]);
    const [editing,setEditing]=useState<RecordItem|'new'|null>(null);
    const [upload,setUpload]=useState<RecordItem|null>(null);
    const blank={code:'',title:'',category:c.categories?.[0] ?? '',reference:'',counterpart:'',date:'',time:'',
        attachments:[] as File[],attachment_content:'',status:c.statuses[0],notes:'',extra:'',scope:c.scopes?.[0] ?? '',person:''};
    const form=useForm(blank);
    const file=useForm({file:null as File|null,content:''});
    function open(r:RecordItem|'new') {
        setPersonSearch('');
        form.setData(r==='new' ? {...blank,date:new Date(Date.now()+7*3600000).toISOString().slice(0,10)} : {...blank,code:r.code ?? '',title:r.title,category:r.category ?? '',reference:r.reference ?? '',
            counterpart:r.counterpart ?? '',date:r.date ?? '',time:r.time?.slice(0,5) ?? '',status:r.status ?? c.statuses[0],
            notes:r.notes ?? '',extra:r.extra ?? '',scope:r.scope ?? '',person:r.person?.toString() ?? ''});
        form.clearErrors();setEditing(r);
    }
    function save() {
        if (!editing || saving) return;
        const data=new FormData();
        form.clearErrors();
        for (const [key,value] of Object.entries(form.data)) {
            if (key==='attachment_content' && !form.data.attachments.length) continue;
            if (typeof value==='string' && value.trim()) data.append(key,value);
        }
        for (const attachment of form.data.attachments) data.append('attachments[]',attachment);
        setSaving(true);
        router.post(editing==='new' ? base : base+'/'+editing.id+'/update',data,{
            preserveScroll:true,onSuccess:()=>{form.reset();setEditing(null);},onError:e=>form.setError(e as Record<string,string>),
            onFinish:()=>setSaving(false),
        });
    }
    const photo=form.data.attachments.some(f=>/\.(jpe?g|png|webp)$/i.test(f.name));
    const invalidFiles=form.data.attachments.length>10 || form.data.attachments.some(f=>f.size>10000000 || !f.size);
    const field=(key:'code'|'title'|'reference'|'counterpart'|'date'|'time'|'scope',label:string,type='text',required=false)=>
        <label className="grid gap-1 text-sm">{label}<Input type={type} maxLength={key==='title'?200:key==='scope'?100:150} required={required} value={form.data[key]} onChange={e=>form.setData(key,e.target.value)} /></label>;
    const select=(key:'category'|'status'|'scope',label:string,options:string[])=>
        <label className="grid gap-1 text-sm">{label}<FormSelect className={nativeSelectClass(selectClass)} value={form.data[key]} onValueChange={selectedValue => form.setData(key,selectedValue)}>
            {options.map(o=><option key={o}>{o}</option>)}</FormSelect></label>;
    return <><Head title={c.title} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">{c.title}</h1>
            <p className="text-muted-foreground text-sm">Kelola data sekretariat untuk divisi {division}.</p></div>
            <Button onClick={()=>open('new')}>Tambah Data</Button></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4">{view.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {['Nomor','Judul / Nama','Divisi','Tanggal','Keterangan','Status','Lampiran','Aksi'].map(view.heading)}
            </TableRow></TableHeader><TableBody>{view.rows.map(r=><TableRow key={r.id} className="border-border border-b">
                <TableCell className="whitespace-nowrap p-2">{r.code ?? '—'}</TableCell><TableCell className="min-w-40 p-2">{r.title}
                    {r.reference && <p className="text-muted-foreground text-xs">{r.reference}</p>}
                    {r.category && <p className="text-muted-foreground text-xs">{r.category}</p>}</TableCell><TableCell className="p-2">{r.owner}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{r.date ?? '—'} {r.time?.slice(0,5)}</TableCell>
                <TableCell className="min-w-52 max-w-sm whitespace-normal p-2">
                    {r.counterpart && <p>{r.counterpart}</p>}{r.scope && <p>{c.scope} · {r.scope}</p>}
                    {r.person && <p>{kind==='visits'?'PIC':'Host'} · {peopleById.get(r.person) ?? 'Tidak aktif'}</p>}
                    {(r.notes || r.extra) && <details><summary className="cursor-pointer text-primary">Lihat rincian</summary>
                        {r.extra && <p className="whitespace-pre-wrap break-words">{c.extra ?? 'Kata kunci'} · {r.extra}</p>}
                        {r.notes && <p className="whitespace-pre-wrap break-words">{r.notes}</p>}</details>}
                </TableCell><TableCell className="p-2"><Badge variant="secondary">{r.status}</Badge></TableCell>
                <TableCell className="p-2">{attachments.filter(a=>a.record_id===r.id).map(a=><div key={a.id} className="flex items-center gap-1">
                    {a.available ? <AttachmentPreview name={a.name} url={base+'/attachments/'+a.id+'/preview'} /> : <span>{a.name} (arsip lama)</span>}
                    {!a.available && can_restore && <LetterAttachmentRestore kind={kind} id={a.id} name={a.name} />}
                    {a.available && <Button size="sm" variant="ghost" onClick={()=>{if(confirm('Hapus lampiran?'))router.post(base+'/attachments/'+a.id+'/delete');}}>×</Button>}
                </div>)}</TableCell><TableCell className="p-2"><div className="flex gap-1">
                    <Button size="sm" variant="outline" onClick={()=>open(r)}>Edit</Button>
                    <Button size="sm" variant="outline" onClick={()=>{file.reset();file.clearErrors();setUpload(r);}}>Lampiran</Button>
                    <Button size="sm" variant="destructive" onClick={()=>{if(confirm('Hapus data dan lampirannya?'))router.post(base+'/'+r.id+'/delete');}}>Hapus</Button>
                </div></TableCell></TableRow>)}</TableBody></Table></div>
            {!view.total && <p className="text-muted-foreground text-sm">Tidak ada data yang cocok.</p>}
        </CardContent></Card>
        <Dialog open={!!editing} onOpenChange={o=>{if(!o && !saving)setEditing(null);}}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader><DialogTitle>{editing==='new' ? 'Tambah Data' : 'Edit Data'}</DialogTitle><DialogDescription>{c.title}</DialogDescription></DialogHeader>
            <form className="space-y-4" onSubmit={e=>{e.preventDefault();save();}}><div className="grid gap-3 sm:grid-cols-2">
                <LetterCodeInput kind={kind} date={form.data.date} category={form.data.category}
                    institution={kind==='coordination' ? form.data.scope : form.data.counterpart}
                    enabled={editing==='new'} value={form.data.code} onChange={v=>form.setData('code',v)} />
                {field('title',c.titleLabel,'text',true)}
                {c.category && select('category',c.category,c.categories ?? [])}
                {(kind==='files' || kind==='confidential') && field('reference','Nomor Referensi','text',true)}
                {c.counterpart && field('counterpart',c.counterpart,'text',kind!=='visits')}
                {field('date','Tanggal','date',true)}{kind!=='confidential' && field('time','Waktu','time',kind!=='files')}
                {select('status','Status',c.statuses)}
                {c.scope && (c.scopes ? select('scope',c.scope,c.scopes) : field('scope',c.scope,'text',true))}
                {(kind==='visits' || kind==='coordination') && <label className="grid gap-1 text-sm">Cari PIC / Host
                    <Input type="search" value={personSearch} placeholder="Ketik nama" onChange={e=>setPersonSearch(e.target.value)} />
                    </label>}
                {(kind==='visits' || kind==='coordination') && <label className="grid gap-1 text-sm">{kind==='visits'?'PIC':'Host'}
                    <FormSelect required className={nativeSelectClass(selectClass)} value={form.data.person} onValueChange={selectedValue => form.setData('person',selectedValue)}>
                        <option value="">Pilih</option>{people.filter(p=>String(p.id)===form.data.person || p.name.toLowerCase().includes(personSearch.trim().toLowerCase())).map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</FormSelect></label>}
            </div>
            <label className="grid gap-1 text-sm">{kind==='files'?'Deskripsi':kind==='coordination'?'Ringkasan':'Catatan'}<Textarea maxLength={10000} value={form.data.notes} onChange={e=>form.setData('notes',e.target.value)} /></label>
            {(c.extra || kind==='files') && <label className="grid gap-1 text-sm">{c.extra ?? 'Kata Kunci'}<Textarea required={kind==='visits'} maxLength={10000} value={form.data.extra} onChange={e=>form.setData('extra',e.target.value)} /></label>}
            <label className="grid gap-2 text-sm">Lampiran baru
                <Input type="file" multiple accept=".pdf,.jpg,.jpeg,.png,.webp,.doc,.docx,.xlsx,.txt" disabled={saving}
                    onChange={e=>form.setData('attachments',Array.from(e.target.files ?? []))} />
                <span className="text-muted-foreground text-xs">Maksimal 10 berkas, masing-masing 10 MB. Lampiran lama tetap tersimpan.</span>
            </label>
            {invalidFiles && <p role="alert" className="text-destructive text-sm">Periksa jumlah dan ukuran berkas. Berkas kosong tidak dapat diunggah.</p>}
            {!!form.data.attachments.length && <>
                <ul className="text-sm">{form.data.attachments.map((f,i)=><li key={i} className="break-all">{f.name} · {(f.size/1024).toFixed(1)} KB</li>)}</ul>
                <label className="grid gap-1 text-sm">Isi lampiran {photo?'(wajib untuk foto)':'(opsional)'}
                    <Textarea rows={5} required={photo} maxLength={10000} value={form.data.attachment_content}
                        onChange={e=>form.setData('attachment_content',e.target.value)} />
                    <span className="text-muted-foreground text-xs">Teks yang Anda isi berlaku untuk semua berkas baru. Kosongkan untuk ekstraksi otomatis pada dokumen yang didukung.</span>
                </label>
            </>}
            {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive">{String(e)}</p>)}
            <DialogFooter><Button type="submit" disabled={invalidFiles || saving}>{saving?'Menyimpan…':'Simpan'}</Button></DialogFooter></form>
        </DialogContent></Dialog>
        <Dialog open={!!upload} onOpenChange={o=>{if(!o)setUpload(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Upload Lampiran</DialogTitle><DialogDescription>{upload?.title}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(upload)file.post(base+'/'+upload.id+'/attachments',{forceFormData:true,onSuccess:()=>setUpload(null)});}}>
                <Input type="file" required accept=".pdf,.jpg,.jpeg,.png,.webp,.doc,.docx,.xlsx,.txt" onChange={e=>file.setData('file',e.target.files?.[0] ?? null)} />
                <label className="grid gap-1 text-sm">Isi lampiran (wajib untuk foto)<Textarea required={/\.(jpe?g|png|webp)$/i.test(file.data.file?.name ?? '')} maxLength={100000} value={file.data.content} onChange={e=>file.setData('content',e.target.value)} /></label>
                {Object.values(file.errors).map((e,i)=><p key={i} role="alert" className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={file.processing}>Upload</Button></DialogFooter></form>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
