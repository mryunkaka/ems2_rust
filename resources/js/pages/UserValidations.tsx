import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { useSearchableTable } from '@/components/table-pagination';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type Account={id:number;name:string;role:string;position:string | null;verified:boolean;active:boolean;registered:string | null;can_change:boolean};
type Confirmation = [number, 'approve' | 'reject'];
export default function UserValidations({accounts,confirmation,unit,can_choose_unit}:{accounts:Account[];confirmation:Confirmation | null;unit:string;can_choose_unit:boolean}) {
    const [pending,setPending]=useState<Confirmation | null>(confirmation);
    const [filter,setFilter]=useState('all');
    const [saving,setSaving]=useState(false);
    const {status}=usePage<{status?:string}>().props;
    const label = (a:Account) => a.verified ? (a.active ? 'Terverifikasi' : 'Verifikasi OK, belum aktif') : 'Belum Verifikasi';
    const list=useSearchableTable(accounts.filter(a=>filter==='all'||(filter==='verified'?a.verified:!a.verified)),{
        Nama:a=>a.name,Role:a=>a.role,Jabatan:a=>a.position,Status:label,'Tanggal Daftar':a=>a.registered,
    },'Cari nama, role, jabatan atau status');
    function decide(a:Account,action:'approve'|'reject') {
        setPending([a.id,action]);
    }
    return <><Head title="User Validation" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">User Validation</h1>
            <p className="text-muted-foreground text-sm">Verifikasi akun pengguna yang terdaftar.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        {can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
            {['roxwood','alta'].map(option => <Link key={option} href={'/dashboard/user-validations?unit='+option}
                className={option===unit?'bg-primary text-primary-foreground rounded-full px-4 py-2 text-sm':'border-border rounded-full border px-4 py-2 text-sm'}>{option==='alta'?'Alta':'Roxwood'}</Link>)}
        </nav>}
        <Card><CardContent className="space-y-4"><div className="flex flex-wrap gap-3">
            <FormSelect className={nativeSelectClass()} value={filter} onValueChange={selectedValue => {setFilter(selectedValue);list.reset();}}>
                <option value="all">Semua status</option><option value="pending">Belum verifikasi</option><option value="verified">Terverifikasi</option></FormSelect></div>
            {list.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {['#','Nama','Role','Jabatan','Status','Tanggal Daftar','Aksi'].map(list.heading)}
            </TableRow></TableHeader><TableBody>{list.rows.map((a,i)=><TableRow key={a.id} className="border-border border-b">
                <TableCell className="p-2">{list.offset+i+1}</TableCell><TableCell className="p-2">{a.name}</TableCell><TableCell className="p-2">{a.role}</TableCell>
                <TableCell className="p-2">{a.position ?? '—'}</TableCell><TableCell className="p-2"><Badge variant={a.verified && a.active ? 'secondary' : 'outline'}>
                    {label(a)}</Badge></TableCell>
                <TableCell className="whitespace-nowrap p-2">{a.registered ?? '—'}</TableCell><TableCell className="p-2">{a.can_change &&
                    <Button variant={a.verified ? 'destructive' : 'outline'} onClick={()=>decide(a,a.verified ? 'reject' : 'approve')}>
                        {a.verified ? 'Cabut Verifikasi' : 'Verifikasi'}</Button>}</TableCell></TableRow>)}</TableBody></Table></div>
            {!list.filtered.length && <p>Tidak ada akun yang sesuai.</p>}
        </CardContent></Card>
        <Dialog open={!!pending} onOpenChange={open=>{if(!open && !saving)setPending(null);}}>
            <DialogContent>
                <DialogHeader><DialogTitle>{pending?.[1]==='approve' ? 'Verifikasi akun' : 'Cabut verifikasi'}</DialogTitle>
                    <DialogDescription>{pending?.[1]==='approve' ? 'Verifikasi dan aktifkan akun ini?' : 'Cabut verifikasi dan nonaktifkan akun ini?'} {accounts.find(a=>a.id===pending?.[0])?.name}</DialogDescription>
                </DialogHeader>
                <DialogFooter><Button variant="outline" disabled={saving} onClick={()=>setPending(null)}>Batal</Button>
                    <Button disabled={saving} variant={pending?.[1]==='reject' ? 'destructive' : 'default'} onClick={()=>{
                        if(!pending || saving) return;
                        setSaving(true);
                        router.post('/dashboard/user-validations/'+pending[0],{action:pending[1],unit},{onSuccess:()=>setPending(null),onFinish:()=>setSaving(false)});
                    }}>Konfirmasi</Button></DialogFooter>
            </DialogContent>
        </Dialog>
    </main></AppShell></>;
}
