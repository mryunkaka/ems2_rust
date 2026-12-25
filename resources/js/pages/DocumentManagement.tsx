import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Folder={id:number;parent:number | null;division:string;name:string};
type Document={id:number;folder:number;division:string;title:string;tags:string | null;status:string;manual:string | null};
type Activity={action:string;note:string | null;actor:string | null;date:string};
type Props={folders:Folder[];documents:Document[];activity:Activity[];divisions:string[];all:boolean;browse_folder:number | null;edit:number | null};
const base='/dashboard/document-management';
const selectClass='border-border bg-background w-full rounded-lg border p-2';
const accept='.pdf,.doc,.docx,.odt,.txt,.md,.csv,.json,.xml,.log,.ini,.xlsx,.xls';

export default function DocumentManagement({folders,documents,activity,divisions,all,browse_folder,edit:initialEdit}:Props) {
    const {status}=usePage<{status?:string}>().props;
    const upload=useForm({folder_id:0,title:'',tags:'',manual_content:'',document:null as File | null});
    const [fileKey,setFileKey]=useState(0);
    const selectedEdit=documents.find(d=>d.id===initialEdit) ?? null;
    const [edit,setEdit]=useState<Document | null>(selectedEdit);
    const editForm=useForm({title:selectedEdit?.title ?? '',tags:selectedEdit?.tags ?? '',
        manual_content:selectedEdit?.manual ?? '',document:null as File | null});
    const [folderAction,setFolderAction]=useState<{kind:'create'|'rename'|'move';folder?:Folder} | null>(null);
    const folderForm=useForm({name:'',parent_id:0,division:'',description:''});
    const [moving,setMoving]=useState<Document|null>(null);
    const move=useForm({action:'move_document',document_id:0,target_folder_id:0});
    const byId=new Map(folders.map(f=>[f.id,f]));
    function path(id:number) {
        const ids=new Set<number>();
        const names:string[]=[];
        let current=byId.get(id);
        while(current && !ids.has(current.id)) {
            ids.add(current.id);
            names.unshift(current.name);
            current=byId.get(current.parent ?? 0);
        }
        return {ids,label:[byId.get(id)?.division,...names].join(' / ')};
    }
    const paths=new Map(folders.map(f=>[f.id,path(f.id)]));
    const folderLabel=(id:number)=>paths.get(id)?.label ?? '—';
    const docs=useSearchableTable(documents.filter(d=>!browse_folder || d.folder===browse_folder),{
        Judul:d=>d.title,Folder:d=>folderLabel(d.folder),Status:d=>d.status,
    },'Cari judul, tag, folder, atau status',d=>[d.tags,d.division]);
    const logs=useSearchableTable(activity,{
        Tanggal:a=>a.date,Aksi:a=>a.action,Pengguna:a=>a.actor,
    },'Cari aktivitas, pengguna, atau catatan',a=>[a.note]);
    function removeFolder(folder:Folder) {
        const subtree=folders.filter(f=>paths.get(f.id)?.ids.has(folder.id));
        const count=documents.filter(d=>paths.get(d.folder)?.ids.has(folder.id)).length;
        const hasContents=subtree.length>1 || count>0;
        const detail=hasContents ? ' beserta '+(subtree.length-1)+' subfolder dan '+count+' dokumen' : '';
        if (confirm('Hapus folder '+folderLabel(folder.id)+detail+' secara permanen?')) {
            router.post('/dashboard/document_manage_action.php',{action:'delete_folder',folder_id:folder.id,force:hasContents?1:0});
        }
    }
    function openEdit(d:Document) {
        editForm.setData({title:d.title,tags:d.tags ?? '',manual_content:d.manual ?? '',document:null});
        editForm.clearErrors();setEdit(d);
    }
    function openFolder(kind:'create'|'rename'|'move',folder?:Folder) {
        folderForm.setData({name:folder?.name ?? '',parent_id:folder?.parent ?? 0,division:folder?.division ?? divisions[0] ?? '',description:''});
        folderForm.clearErrors();setFolderAction({kind,folder});
    }
    function saveFolder() {
        if (!folderAction) return;
        const url=folderAction.kind==='create' ? base+'/folders' : base+'/folders/'+folderAction.folder?.id+'/'+folderAction.kind;
        folderForm.post(url,{onSuccess:() => setFolderAction(null)});
    }
    const folderOptions=(exclude?:number,descendants=false)=>folders.filter(f=>!exclude ||
        (descendants ? !paths.get(f.id)?.ids.has(exclude) : f.id!==exclude))
        .map(f=><option key={f.id} value={f.id}>{folderLabel(f.id)}</option>);
    return <><Head title="Document Management" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Document Management</h1>
            <p className="text-muted-foreground text-sm">Kelola folder dan dokumen divisi{all ? ' lintas divisi' : ''}.</p>
            <Link className="text-primary text-sm underline" href="/dashboard/documents">Buka perpustakaan dokumen</Link></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Upload Dokumen Baru</h2>
            <form className="grid gap-3 sm:grid-cols-2" onSubmit={e => {e.preventDefault();upload.post(base,{forceFormData:true,
                onSuccess:() => {upload.reset();setFileKey(k=>k+1);}});}}>
                <label className="grid gap-1 text-sm">Folder Tujuan<FormSelect required className={nativeSelectClass(selectClass)} value={upload.data.folder_id}
                    onValueChange={selectedValue => upload.setData('folder_id',Number(selectedValue))}><option value={0}>Pilih folder</option>{folderOptions()}</FormSelect></label>
                <label className="grid gap-1 text-sm">Judul Dokumen<Input required maxLength={255} value={upload.data.title}
                    onChange={e => upload.setData('title',e.target.value)} /></label>
                <label className="grid gap-1 text-sm sm:col-span-2">Tag<Input maxLength={255} value={upload.data.tags}
                    onChange={e => upload.setData('tags',e.target.value)} /></label>
                <label className="grid gap-1 text-sm sm:col-span-2">File dokumen<Input key={fileKey} type="file" required accept={accept}
                    onChange={e => upload.setData('document',e.target.files?.[0] ?? null)} /><span className="text-muted-foreground">Maksimal 10 MB.</span></label>
                <label className="grid gap-1 text-sm sm:col-span-2">Isi manual jika ekstraksi gagal<Textarea maxLength={100000}
                    value={upload.data.manual_content} onChange={e => upload.setData('manual_content',e.target.value)} /></label>
                {Object.entries(upload.errors).map(([field, error]) => <p key={field} role="alert" className="text-destructive text-sm">{String(error)}</p>)}
                <Button type="submit" disabled={upload.processing || !upload.data.folder_id}>{upload.processing ? 'Mengunggah…' : 'Upload Dokumen'}</Button>
            </form></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Dokumen</h2>
            <label className="grid gap-1 text-sm">Jelajahi folder<FormSelect className={nativeSelectClass(selectClass)} value={browse_folder ?? 0}
                onValueChange={selectedValue => router.get(base, Number(selectedValue) ? {browse_folder:Number(selectedValue)} : {})}>
                <option value={0}>Semua folder</option>{folderOptions()}</FormSelect></label>
            {docs.controls}{docs.sortControls}
            {!docs.total && <p className="text-muted-foreground">Tidak ada dokumen yang sesuai.</p>}
            {docs.rows.map(d =>
                <div key={d.id} className="border-border flex flex-wrap items-center justify-between gap-2 border-b py-2">
                    <div><Link className="text-primary font-medium" href={'/dashboard/documents/'+d.id}>{d.title}</Link>
                        <p className="text-muted-foreground text-sm">{folderLabel(d.folder)} · {d.status}</p>
                        {d.tags && <p className="text-sm">{d.tags}</p>}</div>
                    <div className="flex flex-wrap gap-2"><Button variant="outline" onClick={() => router.post(base+'/'+d.id+'/extract')}>Ekstrak teks</Button>
                        <Button variant="outline" onClick={() => openEdit(d)}>Edit</Button>
                        {all && <Button variant="outline" disabled={folders.length<2} onClick={()=>{
                            move.setData({action:'move_document',document_id:d.id,target_folder_id:0});
                            move.clearErrors();setMoving(d);
                        }}>Pindah</Button>}
                        <Button variant="destructive" onClick={() => {if(confirm('Hapus dokumen ini?')) router.post(base+'/'+d.id+'/delete');}}>Hapus</Button></div>
                </div>)}</CardContent></Card>
        <Card><CardContent className="space-y-3"><div className="flex items-center justify-between"><h2 className="font-semibold">Folder</h2>
            {all && <Button variant="outline" onClick={() => openFolder('create')}>Buat Folder</Button>}</div>
            {folders.map(f => <div key={f.id} className="border-border flex flex-wrap items-center justify-between gap-2 border-b py-2">
                <Link href={base+'?browse_folder='+f.id} className="text-primary text-sm underline">{folderLabel(f.id)}</Link>{all && <div className="flex flex-wrap gap-2">
                    <Button variant="outline" onClick={() => openFolder('rename',f)}>Nama</Button>
                    <Button variant="outline" onClick={() => openFolder('move',f)}>Pindah</Button>
                    <Button variant="destructive" onClick={()=>removeFolder(f)}>Hapus</Button>
                </div>}</div>)}</CardContent></Card>
        <Card><CardContent className="space-y-2"><h2 className="font-semibold">Riwayat Aktivitas</h2>
            {logs.controls}{logs.sortControls}
            {logs.rows.map((a,i) => <p key={i} className="border-border border-b py-2 text-sm"><Badge variant="secondary">{a.action}</Badge> {a.note} · {a.actor} · {a.date}</p>)}
        </CardContent></Card>
        <Dialog open={!!moving} onOpenChange={o=>{if(!o && !move.processing)setMoving(null);}}>
            <DialogContent><DialogHeader><DialogTitle>Pindahkan dokumen</DialogTitle>
                <DialogDescription>{moving?.title} · {moving && folderLabel(moving.folder)}</DialogDescription></DialogHeader>
                <form className="space-y-3" onSubmit={e=>{
                    e.preventDefault();
                    if (moving && move.data.target_folder_id && !move.processing)
                        move.post('/dashboard/document_manage_action.php',{onSuccess:()=>setMoving(null)});
                }}>
                    <label className="grid gap-1 text-sm">Folder tujuan<FormSelect className={nativeSelectClass(selectClass)}
                        value={move.data.target_folder_id} onValueChange={v=>move.setData('target_folder_id',Number(v))}>
                        <option value={0}>Pilih folder tujuan</option>{folderOptions(moving?.folder)}
                    </FormSelect></label>
                    {move.data.target_folder_id>0 && byId.get(move.data.target_folder_id)?.division!==moving?.division &&
                        <p role="status" className="text-sm">Hak akses dokumen akan mengikuti divisi folder tujuan.</p>}
                    {Object.values(move.errors).map((error,i)=><p role="alert" className="text-destructive" key={i}>{error}</p>)}
                    <DialogFooter><Button type="submit" disabled={move.processing || !move.data.target_folder_id}>Pindahkan</Button></DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
        <Dialog open={!!edit} onOpenChange={o => {if(!o)setEdit(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Edit Dokumen</DialogTitle><DialogDescription>File pengganti bersifat opsional.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => {e.preventDefault();if(edit)editForm.post(base+'/'+edit.id+'/update',{forceFormData:true,onSuccess:()=>setEdit(null)});}}>
                <label className="grid gap-1 text-sm">Judul<Input required maxLength={255} value={editForm.data.title} onChange={e=>editForm.setData('title',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Tag<Input maxLength={255} value={editForm.data.tags} onChange={e=>editForm.setData('tags',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Ganti File<Input type="file" accept={accept} onChange={e=>editForm.setData('document',e.target.files?.[0] ?? null)} /></label>
                <label className="grid gap-1 text-sm">Isi Manual {edit && ['failed','unsupported'].includes(edit.status) ? '(wajib)' : '(opsional)'}<Textarea
                    required={!!edit && ['failed','unsupported'].includes(edit.status)} maxLength={100000} value={editForm.data.manual_content}
                    onChange={e=>editForm.setData('manual_content',e.target.value)} /></label>
                {Object.values(editForm.errors).map((e,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={editForm.processing}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!folderAction} onOpenChange={o=>{if(!o)setFolderAction(null);}}><DialogContent>
            <DialogHeader><DialogTitle>{folderAction?.kind==='create' ? 'Buat Folder' : folderAction?.kind==='rename' ? 'Ubah Nama Folder' : 'Pindah Folder'}</DialogTitle>
                <DialogDescription>Atur folder dan division pemilik.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();saveFolder();}}>
                {folderAction?.kind!=='move' && <label className="grid gap-1 text-sm">Nama<Input required maxLength={150} value={folderForm.data.name}
                    onChange={e=>folderForm.setData('name',e.target.value)} /></label>}
                {folderAction?.kind==='create' && <label className="grid gap-1 text-sm">Deskripsi
                    <Textarea maxLength={255} value={folderForm.data.description}
                        onChange={e=>folderForm.setData('description',e.target.value)} /></label>}
                {folderAction?.kind!=='rename' && <><label className="grid gap-1 text-sm">Folder Induk<FormSelect className={nativeSelectClass(selectClass)}
                    value={folderForm.data.parent_id} onValueChange={selectedValue => folderForm.setData('parent_id',Number(selectedValue))}>
                    <option value={0}>Folder utama</option>{folderOptions(folderAction?.folder?.id,true)}</FormSelect></label>
                    {folderForm.data.parent_id===0 && all && <label className="grid gap-1 text-sm">Division<FormSelect className={nativeSelectClass(selectClass)}
                        value={folderForm.data.division} onValueChange={selectedValue => folderForm.setData('division',selectedValue)}>
                        {divisions.map(d=><option key={d}>{d}</option>)}</FormSelect></label>}</>}
                {Object.values(folderForm.errors).map((e,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={folderForm.processing}>Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}
