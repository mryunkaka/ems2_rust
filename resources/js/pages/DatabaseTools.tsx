import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Backup = {name:string;size:number;created_at_ms:number};

export default function DatabaseTools({ready,backups}:{ready:boolean;backups:Backup[]}) {
    const form=useForm({file:null as File|null,confirmation:'',pin:''});
    const {status}=usePage<{status?:string}>().props;
    return <><Head title="Database Tools" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Database Tools</h1><p className="text-muted-foreground text-sm">Ekspor dan pulihkan cadangan PostgreSQL aplikasi.</p></header>
        {status&&<p role="status">{status}</p>}
        {!ready&&<p role="alert" className="text-destructive">Konfigurasi cadangan server belum tersedia.</p>}
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Database Export</h2>
            <p className="text-muted-foreground text-sm">Cadangan berisi data sensitif. Simpan file di lokasi aman.</p>
            <p className="text-muted-foreground text-sm">SQL PostgreSQL dapat dibaca sebagai teks. Cadangan aplikasi memakai format biner bertanda tangan.</p>
            <div className="flex flex-wrap gap-2">{ready ? <>
                <Button render={<a href="/dashboard/database-tools/export-sql" />}>Ekspor SQL</Button>
                <Button variant="outline" render={<a href="/dashboard/database-tools/export" />}>Unduh Cadangan</Button>
            </> : <><Button disabled>Ekspor SQL</Button><Button disabled variant="outline">Unduh Cadangan</Button></>}</div></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Database Restore</h2>
            <p className="text-muted-foreground text-sm">Gunakan cadangan aplikasi atau SQL PostgreSQL bertanda tangan dari versi migrasi yang sama. Cadangan kondisi saat ini dibuat sebelum pemulihan. SQL MySQL tidak dapat dipulihkan langsung.</p>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(confirm('Lanjutkan penggantian database?'))form.post('/dashboard/database-tools/restore',{forceFormData:true,onSuccess:()=>form.reset()});}}>
                <label className="grid gap-1 text-sm">File Cadangan<Input type="file" required accept=".emsbackup,.sql" onChange={e=>form.setData('file',e.target.files?.[0]??null)} /></label>
                <label className="grid gap-1 text-sm">Ketik GANTI DATABASE<Input required value={form.data.confirmation} onChange={e=>form.setData('confirmation',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">PIN Anda<Input type="password" autoComplete="current-password" required value={form.data.pin} onChange={e=>form.setData('pin',e.target.value)} /></label>
                {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <Button type="submit" variant="destructive" disabled={!ready||form.processing||form.data.confirmation!=='GANTI DATABASE'}>Pulihkan Database</Button>
            </form></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Backup History</h2>
            {backups.length===0 ? <p className="text-muted-foreground text-sm">Belum ada cadangan tersimpan.</p> :
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {['Nama','Waktu','Ukuran','Aksi'].map(label=><TableHead key={label} className="border-border border-b p-2">{label}</TableHead>)}
            </TableRow></TableHeader><TableBody>{backups.map(backup=><TableRow key={backup.name} className="border-border border-b">
                <TableCell className="whitespace-nowrap p-2 font-mono text-xs">{backup.name}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{new Intl.DateTimeFormat('id-ID',{dateStyle:'medium',timeStyle:'medium',timeZone:'Asia/Jakarta'}).format(backup.created_at_ms)}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{(backup.size/1024).toLocaleString('id-ID',{maximumFractionDigits:1})} KB</TableCell>
                <TableCell className="p-2"><Button variant="outline" render={<a href={'/dashboard/database-tools/backups/'+encodeURIComponent(backup.name)} />}>Unduh</Button></TableCell>
            </TableRow>)}</TableBody></Table></div>}
        </CardContent></Card>
    </main></AppShell></>;
}
