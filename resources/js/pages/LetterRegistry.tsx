import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { LetterAttachmentRestore } from '@/components/letter-attachment-restore';
import { AppShell } from '@/components/app-shell/app-shell';
import { LetterCodeInput } from '@/components/letter-code-input';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Kind='incoming'|'outgoing'|'minutes';
type Entry={kind:Kind;data:Record<string,string|number|null>};
type Attachment={id:number;kind:Kind;parent:number;name:string|null;available:boolean};
type Props={entries:Entry[];attachments:Attachment[];people:{id:number;name:string}[];monitor:boolean;can_restore:boolean;division:string};
const labels={incoming:'Incoming Letters',outgoing:'Outgoing Letters',minutes:'Meeting Minutes'};
const selectClass='border-border bg-background w-full rounded-lg border p-2';
const photo=(f:File)=>/\.(jpe?g|png|webp)$/i.test(f.name);
const accepted='.pdf,.jpg,.jpeg,.png,.webp,.doc,.docx,.xlsx,.txt';
const blank={attachments:[] as File[],attachment_content:'',kind:'incoming' as Kind,code:'',institution:'',contact:'',phone:'',title:'',body:'',decisions:'',follow_up:'',participants:'',date:'',time:'',scope:'',target:'',incoming:'',outgoing:''};
const text=(e:Entry,k:string)=>String(e.data[k]??'');
function title(e:Entry) { return text(e,e.kind==='incoming'?'meeting_topic':e.kind==='outgoing'?'subject':'meeting_title'); }
function code(e:Entry) { return text(e,e.kind==='incoming'?'letter_code':e.kind==='outgoing'?'outgoing_code':'minutes_code'); }
export default function LetterRegistry({entries,attachments,people,monitor,can_restore,division}:Props) {
    const [tab,setTab]=useState<Kind>('incoming');
    const [saving,setSaving]=useState(false);
    const [lookup,setLookup]=useState('');
    const [editing,setEditing]=useState<Entry|'new'|null>(null);
    const [upload,setUpload]=useState<Entry|null>(null);

    const form=useForm(blank);
    const file=useForm({file:null as File|null,content:''});
    const {status}=usePage<{status?:string}>().props;
    const list=useSearchableTable(entries.filter(e=>e.kind===tab),{
        Kode:code,Judul:title,Instansi:e=>text(e,'institution_name'),Divisi:e=>text(e,'division_scope'),
        Tanggal:e=>text(e,'meeting_date')||text(e,'appointment_date'),
        'Status / Revisi':e=>text(e,'status')||text(e,'revision_label')||text(e,'revision_count'),
    },'Cari nomor, subjek, instansi, atau nama',e=>[text(e,'sender_name'),text(e,'recipient_name'),text(e,'participants')],null,25);
    const needsText=form.data.attachments.some(photo);
    const invalidFiles=form.data.attachments.length>10 || form.data.attachments.some(f=>!f.size || f.size>5000000);
    const match=(value:string)=>value.toLowerCase().includes(lookup.trim().toLowerCase());
    const related=(kind:'incoming'|'outgoing')=>entries.filter(e=>e.kind===kind &&
        (text(e,'id')===form.data[kind] || match([code(e),title(e),text(e,'institution_name')].join(' '))));
    function open(e:Entry|'new') {
        if(e==='new')form.setData({...blank,kind:tab,scope:division});
        else {
            const k=e.kind;
            form.setData({...blank,kind:k,code:code(e),institution:text(e,'institution_name'),contact:text(e,k==='incoming'?'sender_name':'recipient_name'),
                phone:text(e,k==='incoming'?'sender_phone':'recipient_contact'),title:title(e),body:text(e,k==='incoming'?'notes':k==='outgoing'?'letter_body':'summary'),
                decisions:text(e,'decisions'),follow_up:text(e,'follow_up'),participants:text(e,'participants'),
                date:text(e,k==='minutes'?'meeting_date':'appointment_date'),time:text(e,k==='minutes'?'meeting_time':'appointment_time').slice(0,5),
                scope:text(e,'division_scope'),target:text(e,'target_user_id'),incoming:text(e,'incoming_letter_id'),outgoing:text(e,'outgoing_letter_id')});
        }
        setLookup('');form.clearErrors();setEditing(e);
    }
    function save() {
        if (!editing || saving || invalidFiles) return;
        const d=form.data;
        const payload=new FormData();
        for (const [key,value] of Object.entries(d)) {
            if (key==='attachment_content' && !d.attachments.length) continue;
            if (typeof value==='string' && value.trim()) payload.append(key,value);
        }
        for (const attachment of d.attachments) payload.append('attachments[]',attachment);
        setSaving(true);
        form.clearErrors();
        router.post(editing==='new'?'/dashboard/letter-registry':'/dashboard/letter-registry/'+text(editing,'id')+'/update',payload,{
            preserveScroll:true,onFinish:()=>setSaving(false),
            onSuccess:()=>{setTab(d.kind);list.reset();setEditing(null);form.reset();},
            onError:e=>form.setError(e as Record<string,string>)});
    }
    const field=(k:'code'|'institution'|'contact'|'phone'|'title'|'date'|'time',label:string,type='text',required=false)=>
        <label className="grid gap-1 text-sm">{label}<Input type={type} required={required} list={k==='title' && form.data.kind==='minutes'?'meeting-titles':undefined}
            maxLength={k==='title'?255:k==='phone'?64:type==='text'?160:undefined} value={form.data[k]} onChange={e=>form.setData(k,e.target.value)} /></label>;
    return <><Head title={monitor?'Letter Monitoring':'Letter Registry'} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">{monitor?'Letter Monitoring':'Letter Registry'}</h1>
            <p className="text-muted-foreground text-sm">Pantau surat masuk, surat keluar, dan notulen rapat.</p></div>
            {!monitor&&<Button onClick={()=>open('new')}>Tambah Data</Button>}</header>
        {status&&<p role="status">{status}</p>}
        <Card><CardContent className="space-y-4">
            <div className="flex flex-wrap gap-2">{(Object.keys(labels) as Kind[]).map(k=><Button key={k} variant={tab===k?'default':'outline'} onClick={()=>{setTab(k);list.reset();}}>{labels[k]}</Button>)}</div>
            {list.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow className="bg-sky-100/80">
                {['Kode','Judul','Instansi','Divisi','Tanggal','Status / Revisi','Lampiran','Aksi'].map(list.heading)}</TableRow></TableHeader>
                <TableBody>{list.rows.map(e=><TableRow key={text(e,'id')} className="border-b">
                    {[code(e),title(e),text(e,'institution_name')||'—',text(e,'division_scope'),text(e,'meeting_date')||text(e,'appointment_date')||'—'].map((v,i)=><TableCell key={i} className="whitespace-nowrap p-3">{v}</TableCell>)}
                    <TableCell className="p-3"><Badge variant="secondary">{text(e,'status')||text(e,'revision_label')||'Rev. '+(text(e,'revision_count')||'0')}</Badge></TableCell>
                    <TableCell className="p-3">{attachments.filter(a=>a.kind===e.kind&&a.parent===Number(e.data.id)).map(a=><div key={a.id}>{a.available?
                        <a rel="noreferrer" className="text-primary underline" href={'/dashboard/letter-registry/'+e.kind+'/'+e.data.id+'/attachments/'+a.id} target="_blank">{a.name??'Lampiran'}</a>:<span>{a.name??'Lampiran lama'}</span>}
                        {!a.available && !monitor && can_restore && <LetterAttachmentRestore kind={e.kind} id={a.id} name={a.name} />}
                        {!monitor&&<Button size="sm" variant="ghost" onClick={()=>{if(confirm('Hapus lampiran?'))router.post('/dashboard/letter-registry/'+e.kind+'/'+e.data.id+'/attachments/'+a.id+'/delete');}}>×</Button>}</div>)}</TableCell>
                    <TableCell className="p-3"><div className="flex gap-1">
                        <Button size="sm" variant="outline" onClick={()=>open(e)}>{monitor?'Detail':'Edit'}</Button>
                        {!monitor&&<><Button size="sm" variant="outline" onClick={()=>{file.reset();file.clearErrors();setUpload(e);}}>Lampiran</Button>
                        {e.kind==='incoming'&&text(e,'status')==='unread'&&<Button size="sm" variant="outline" onClick={()=>router.post('/dashboard/letter-registry/'+e.data.id+'/read')}>Baca</Button>}
                        <Button size="sm" variant="destructive" onClick={()=>{if(confirm('Hapus data ini?'))router.post('/dashboard/letter-registry/'+e.kind+'/'+e.data.id+'/delete');}}>Hapus</Button></>}
                    </div></TableCell>
                </TableRow>)}</TableBody></Table></div>
            {!list.total && <p className="text-muted-foreground">Tidak ada data yang sesuai.</p>}
        </CardContent></Card>
        <Dialog open={!!editing} onOpenChange={o=>{if(!o && !saving)setEditing(null);}}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-3xl">
            <DialogHeader><DialogTitle>{monitor?'Detail':editing==='new'?'Tambah':'Edit'} {labels[form.data.kind]}</DialogTitle><DialogDescription>Data surat dan jadwal.</DialogDescription></DialogHeader>
            <form className="space-y-4" onSubmit={e=>{e.preventDefault();if(!monitor)save();}}>
                <fieldset disabled={monitor || saving} className="grid gap-3 sm:grid-cols-2">
                    <label className="grid gap-1 text-sm">Jenis<FormSelect className={nativeSelectClass(selectClass)} disabled={editing!=='new'} value={form.data.kind} onValueChange={value=>{
                        if (value===form.data.kind) return;
                        setLookup('');
                        form.setData({...form.data,kind:value as Kind,code:'',incoming:'',outgoing:'',target:''});
                    }}>
                        {(Object.keys(labels) as Kind[]).map(k=><option key={k} value={k}>{labels[k]}</option>)}</FormSelect></label>
                    <LetterCodeInput kind={form.data.kind} date={form.data.date} incoming={form.data.incoming} outgoing={form.data.outgoing}
                        institution={form.data.kind==='minutes' ? (text(entries.find(e=>e.kind==='outgoing'&&text(e,'id')===form.data.outgoing)??{kind:'minutes',data:{}},'institution_name') ||
                            text(entries.find(e=>e.kind==='incoming'&&text(e,'id')===form.data.incoming)??{kind:'minutes',data:{}},'institution_name') || 'SR') : form.data.institution}
                        enabled={editing==='new'} value={form.data.code} onChange={v=>form.setData('code',v)} />
                    {field('title',form.data.kind==='minutes'?'Judul Rapat':'Subjek / Agenda','text',true)}
                    <datalist id="meeting-titles"><option value="Notulen Rapat Internal/External 10-1 Rumah Sakit" /></datalist>
                    {form.data.kind!=='minutes'&&<>{field('institution','Instansi','text',true)}{field('contact',form.data.kind==='incoming'?'Pengirim':'Penerima')}{field('phone','Kontak')}</>}
                    {field('date','Tanggal','date',form.data.kind!=='outgoing')}{field('time','Waktu','time',form.data.kind!=='outgoing')}
                    <label className="grid gap-1 text-sm">Divisi<FormSelect className={nativeSelectClass(selectClass)} value={form.data.scope} onValueChange={selectedValue => form.setData('scope',selectedValue)}>{!([division].includes(form.data.scope)) && form.data.scope && <option value={form.data.scope}>{form.data.scope}</option>}<option value={division}>{division}</option></FormSelect></label>
                    {!monitor && <Input className="sm:col-span-2" type="search" aria-label="Cari tujuan atau surat terkait"
                        placeholder={form.data.kind==='incoming'?'Cari nama tujuan':'Cari nomor, instansi, atau judul surat terkait'}
                        value={lookup} onChange={e=>setLookup(e.target.value)} />}
                    {form.data.kind==='incoming'&&<label className="grid gap-1 text-sm">Tujuan<FormSelect className={nativeSelectClass(selectClass)} value={form.data.target} onValueChange={selectedValue => form.setData('target',selectedValue)}>
                        <option value="">Pilih</option>{people.filter(p=>String(p.id)===form.data.target || match(p.name)).map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</FormSelect></label>}
                    {form.data.kind!=='incoming'&&<label className="grid gap-1 text-sm">Surat Masuk<FormSelect className={nativeSelectClass(selectClass)} value={form.data.incoming} onValueChange={selectedValue => form.setData('incoming',selectedValue)}>
                        <option value="">Tanpa terkait</option>{related('incoming').map(e=><option key={text(e,'id')} value={text(e,'id')}>{code(e)} · {text(e,'institution_name')} · {title(e)}</option>)}</FormSelect></label>}
                    {form.data.kind==='minutes'&&<label className="grid gap-1 text-sm">Surat Keluar<FormSelect className={nativeSelectClass(selectClass)} value={form.data.outgoing} onValueChange={selectedValue => form.setData('outgoing',selectedValue)}>
                        <option value="">Tanpa terkait</option>{related('outgoing').map(e=><option key={text(e,'id')} value={text(e,'id')}>{code(e)} · {text(e,'institution_name')} · {title(e)}</option>)}</FormSelect></label>}
                    {(['body',...(form.data.kind==='minutes'?['participants','decisions','follow_up']:[])] as ('body'|'participants'|'decisions'|'follow_up')[]).map(k=>
                        <label key={k} className="grid gap-1 text-sm">{{body:'Isi / Ringkasan',participants:'Peserta',decisions:'Keputusan',follow_up:'Tindak Lanjut'}[k]}
                            <Textarea rows={k==='body'?5:3} maxLength={100000} required={k==='participants' || (k==='body' && form.data.kind!=='incoming')} value={form.data[k]} onChange={e=>form.setData(k,e.target.value)} /></label>)}
                    {!monitor && <div className="space-y-2 sm:col-span-2">
                        <label className="grid gap-1 text-sm">Lampiran
                            <Input type="file" multiple accept={accepted} onChange={e=>form.setData('attachments',Array.from(e.target.files ?? []))} />
                        </label>
                        <p className="text-muted-foreground text-sm">Maksimal 10 berkas, masing-masing 5 MB. Lampiran baru ditambahkan ke berkas yang sudah ada.</p>
                        {invalidFiles && <p role="alert" className="text-destructive">Periksa jumlah dan ukuran berkas. Berkas kosong tidak dapat disimpan.</p>}
                        {!!form.data.attachments.length && <>
                            <ul className="text-sm">{form.data.attachments.map((f,i)=><li key={i} className="break-all">{f.name} · {Math.ceil(f.size/1024)} KB</li>)}</ul>
                            <label className="grid gap-1 text-sm">Isi dokumen {needsText?'(wajib untuk foto)':'(opsional)'}
                                <Textarea rows={5} required={needsText} maxLength={100000} value={form.data.attachment_content} onChange={e=>form.setData('attachment_content',e.target.value)} />
                            </label>
                        </>}
                    </div>}
                </fieldset>
                {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive">{String(e)}</p>)}
                {!monitor&&<DialogFooter><Button type="submit" disabled={saving || invalidFiles || (needsText && !form.data.attachment_content.trim())}>{saving?'Menyimpan…':'Simpan'}</Button></DialogFooter>}
            </form>
        </DialogContent></Dialog>
        <Dialog open={!!upload} onOpenChange={o=>{if(!o)setUpload(null);}}><DialogContent><DialogHeader><DialogTitle>Upload Lampiran</DialogTitle><DialogDescription>{upload&&title(upload)}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(upload)file.post('/dashboard/letter-registry/'+upload.kind+'/'+upload.data.id+'/attachments',{forceFormData:true,onSuccess:()=>setUpload(null)});}}>
                <Input type="file" required accept={accepted} onChange={e=>file.setData('file',e.target.files?.[0]??null)} />
                <label className="grid gap-1 text-sm">Isi dokumen {file.data.file && photo(file.data.file)?'(wajib untuk foto)':'(opsional)'}<Textarea maxLength={100000} required={!!file.data.file && photo(file.data.file)} value={file.data.content} onChange={e=>file.setData('content',e.target.value)} /></label>
                <p className="text-muted-foreground text-sm">Maksimal 5 MB.</p>
                {file.data.file && file.data.file.size>5000000 && <p role="alert" className="text-destructive">Ukuran berkas melebihi 5 MB.</p>}
                {Object.values(file.errors).map((e,i)=><p key={i} role="alert" className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={file.processing || !file.data.file || file.data.file.size>5000000}>Upload</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}
