import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { useSearchableTable } from '@/components/table-pagination';

type FileItem={path:string;bytes:number;modified:number|null;referenced:boolean;removable:boolean};
type FileReference={path:string;sources:string[];exists:boolean};
type DeploymentEvent={timestamp:string;result:string;detail:string};
type DeploymentHistory=DeploymentEvent & {branch:string;commit:string;dirty:boolean;events:DeploymentEvent[]};
type Props={history?:DeploymentHistory|null;kind:'storage'|'deployment';files?:FileItem[];references?:FileReference[];total_bytes?:number;orphan_bytes?:number;service?:{name:string;active:boolean;substate:string;pid:number|null;started:string};revision?:string|null;dirty?:boolean|null};
export default function Operations({kind,files=[],references=[],total_bytes=0,orphan_bytes=0,service,revision,dirty,history}:Props) {
    useEffect(()=>{
        if(kind!=='deployment') return;
        const timer=window.setInterval(()=>{
            if(!document.hidden) router.reload({only:['history','service','revision','dirty']});
        },30000);
        return ()=>window.clearInterval(timer);
    },[kind]);
    const [orphansOnly,setOrphansOnly]=useState(false);
    const [mode,setMode]=useState<'files'|'references'>('files');
    const [cleaning,setCleaning]=useState(false);
    const {status}=usePage<{status?:string}>().props;
    const title=kind==='storage'?'Storage Audit':'Deployment Monitoring';
    const bytes=(n:number)=>n>=1048576?`${(n/1048576).toFixed(2)} MB`:n>=1024?`${(n/1024).toFixed(2)} KB`:`${n} B`;
    const modified=(time?:number|null)=>time?new Date(time*1000).toLocaleString('id-ID',{timeZone:'Asia/Jakarta'})+' WIB':'—';
    const byPath=new Map(files.map(f=>[f.path,f]));
    const list=useSearchableTable(orphansOnly?files.filter(f=>!f.referenced):files,{
        Path:f=>f.path,Ukuran:f=>f.bytes,Diubah:f=>f.modified,Referensi:f=>f.referenced?'Terpakai':'Belum terdeteksi',
    },'Cari file, ukuran atau status',f=>[bytes(f.bytes),modified(f.modified)],{key:'Ukuran',descending:true},25);
    const refs=useSearchableTable(references,{
        Path:r=>r.path,Ukuran:r=>byPath.get(r.path)?.bytes,Diubah:r=>byPath.get(r.path)?.modified,
        Sumber:r=>r.sources.join(', '),Status:r=>r.exists?'Tersedia':'Tidak ditemukan',
    },'Cari path, sumber atau status',r=>[modified(byPath.get(r.path)?.modified)],{key:'Ukuran',descending:true},25);
    const removable = list.filtered.filter(f=>f.removable);
    return <><Head title={title} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">{title}</h1>
            <p className="text-muted-foreground text-sm">{kind==='storage'?'Periksa file aplikasi dan referensinya.':'Status layanan dan versi aplikasi.'}</p></div>
            <Button variant="outline" onClick={()=>router.reload()}>Muat Ulang</Button></header>
        {status&&<p role="status">{status}</p>}
        {kind==='deployment'&&<Card><CardContent className="space-y-3"><h2 className="font-semibold">{service?.name}</h2>
            <Badge variant={service?.active?'default':'secondary'}>{service?.substate??'unknown'}</Badge>
            <p>PID: {service?.pid??'—'}</p><p>Mulai: {service?.started??'—'}</p><p>Commit: {revision??'—'}</p>
            <p>Perubahan lokal: {dirty==null?'—':dirty?'Ada':'Tidak ada'}</p></CardContent></Card>}
        {kind==='deployment'&&<Card><CardContent className="space-y-4">
            <h2 className="font-semibold">Hasil Deployment Terakhir</h2>
            {history?<><Badge variant={history.result==='failed'?'destructive':history.result==='success'?'default':'secondary'}>
                {history.result==='success'?'Berhasil':history.result==='failed'?'Gagal':'Berjalan'}</Badge>
                <dl className="grid gap-3 text-sm sm:grid-cols-2">
                    <div><dt className="text-muted-foreground">Waktu</dt><dd>{new Date(history.timestamp).toLocaleString('id-ID',{timeZone:'Asia/Jakarta'})} WIB</dd></div>
                    <div><dt className="text-muted-foreground">Branch</dt><dd>{history.branch}</dd></div>
                    <div className="sm:col-span-2"><dt className="text-muted-foreground">Commit</dt><dd className="break-all font-mono">{history.commit||'—'}{history.dirty?' · perubahan lokal':''}</dd></div>
                    <div className="sm:col-span-2"><dt className="text-muted-foreground">Detail</dt><dd>{history.detail}</dd></div>
                </dl></>:<p className="text-muted-foreground text-sm">Belum ada deployment tercatat.</p>}
        </CardContent></Card>}
        {kind==='deployment'&&<Card><CardContent className="space-y-3">
            <h2 className="font-semibold">Riwayat Perubahan dan Error</h2>
            {history?.events.length?<div className="divide-y">{[...history.events].reverse().map((event,index)=>
                <div key={index} className="space-y-1 py-2 text-sm"><p>{event.detail}</p>
                    <p className="text-muted-foreground text-xs">{new Date(event.timestamp).toLocaleString('id-ID',{timeZone:'Asia/Jakarta'})} WIB</p></div>)}</div>
                :<p className="text-muted-foreground text-sm">Belum ada riwayat deployment.</p>}
        </CardContent></Card>}
        {kind==='storage'&&<div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">{[
            ['Total File',files.length],['Ukuran Storage',bytes(total_bytes)],['File Tercatat',references.length],
            ['File Tanpa Referensi',files.filter(f=>!f.referenced).length],['Ukuran Tanpa Referensi',bytes(orphan_bytes)],
        ].map(([label,value])=><Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-xl font-semibold">{value}</p></CardContent></Card>)}</div>}
        {kind==='storage'&&<Card><CardContent className="space-y-4"><div className="flex flex-wrap gap-2">
            <Button variant={mode==='files'?'default':'outline'} onClick={()=>{setMode('files');}}>File Storage</Button>
            <Button variant={mode==='references'?'default':'outline'} onClick={()=>{setMode('references');}}>Referensi Database</Button>
            {mode==='files'&&<Button aria-pressed={orphansOnly} variant={orphansOnly?'default':'outline'} onClick={()=>{setOrphansOnly(!orphansOnly);list.reset();}}>Hanya tanpa referensi</Button>}
            {mode==='files'&&removable.length>0&&<Button variant="destructive" disabled={cleaning} onClick={()=>{
                const paths=removable.slice(0,500).map(f=>f.path);
                if(window.prompt(`Hapus hingga ${paths.length} file unggahan tanpa referensi dari hasil filter semua halaman? Ketik HAPUS FILE untuk melanjutkan.`)==='HAPUS FILE')
                    router.post('/dashboard/storage-audit/delete-files',{paths,confirmation:'HAPUS FILE'},{onStart:()=>setCleaning(true),onFinish:()=>setCleaning(false)});
            }}>{cleaning?'Memeriksa referensi...':'Hapus tanpa referensi ('+Math.min(500,removable.length)+')'}</Button>}
        </div>
            {mode==='references'?refs.controls:list.controls}
            {mode==='references'?<div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow className="bg-sky-100/80">
                {['Path','Ukuran','Diubah','Sumber','Status'].map(refs.heading)}</TableRow></TableHeader><TableBody>
                {refs.rows.map(r=><TableRow key={r.path} className="border-b"><TableCell className="break-all p-3">{r.path}</TableCell>
                    <TableCell>{byPath.has(r.path)?bytes(byPath.get(r.path)!.bytes):'—'}</TableCell>
                    <TableCell>{modified(byPath.get(r.path)?.modified)}</TableCell>
                    <TableCell className="p-3">{r.sources.join(', ')}</TableCell><TableCell className="p-3"><Badge variant={r.exists?'secondary':'destructive'}>{r.exists?'Tersedia':'Tidak ditemukan'}</Badge></TableCell></TableRow>)}
            </TableBody></Table></div>:<>
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow className="bg-sky-100/80">{['Path','Ukuran','Diubah','Referensi','Aksi'].map(list.heading)}</TableRow></TableHeader>
                <TableBody>{list.rows.map(f=><TableRow key={f.path} className="border-b"><TableCell className="p-3">{f.path}</TableCell><TableCell className="whitespace-nowrap p-3">{bytes(f.bytes)}</TableCell>
                    <TableCell className="whitespace-nowrap p-3">{modified(f.modified)}</TableCell>
                    <TableCell className="p-3">{f.referenced?'Terpakai':'Belum terdeteksi'}</TableCell><TableCell className="p-3">{f.removable&&<Button size="sm" variant="destructive" onClick={()=>{if(confirm('Hapus file ini jika tidak memiliki referensi database?'))router.post('/dashboard/storage-audit/delete',{path:f.path});}}>Hapus</Button>}</TableCell></TableRow>)}</TableBody></Table></div></>}
            {!(mode==='references'?refs.total:list.total) && <p>Tidak ada berkas yang cocok.</p>}
        </CardContent></Card>}
    </main></AppShell></>;
}
