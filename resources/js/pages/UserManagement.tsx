import { SortHeading, TablePagination, useTableView } from '@/components/table-pagination';
import type { ReactNode } from 'react';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Account = {id:number;can_edit:boolean;protected:boolean; full_name:string; role:string; position:string|null; division:string|null; unit_code:string|null;
    batch:number|null; citizen_id:string|null; medical_code:string|null; no_hp_ic:string|null; jenis_kelamin:string|null; birth:string|null;
    active:boolean; verified:boolean; all_units:boolean; documents_verified:boolean; resign_reason:string|null;
    joined:string|null; last_pharmacy_login:string|null; old_pharmacy_login:boolean; documents:{key:string;label:string|null;available:boolean;recovered:boolean}[];
    member_status:'active'|'cuti'|'resign';
    promotion_dates:{paramedic:string|null;co_asst:string|null;doctor:string|null;specialist:string|null;manager:string|null}};
type IdentityFinding = {source:string;remote_name:string;staff_id:string|null;remote_citizen_id:string|null;account_name:string|null;citizen_id:string|null;finding:string;action:string};
type Props = {accounts:Account[]; all:boolean; can_delete:boolean; can_recover:boolean; can_view_identity_audit:boolean; unit:string; current_id:number; identity_findings:IdentityFinding[]; identity_checked:string|null; duty_checked:string|null};
const roles=['Staff','Interviewer & Trainer','Probation Manager','Assisten Manager','Lead Manager','Head Manager','Vice Director','Director'];
function roleLabel(role: string) {
    const key = role.trim().replace(/\s+/g, ' ').toLowerCase();
    if (key === 'manager') return 'Head Manager';
    if (key === 'staff manager' || key === 'assistant manager') return 'Assisten Manager';
    if (key === 'probation_manager') return 'Probation Manager';
    if (['interviewer and trainer','interviewer trainer','i&t','i & t','it'].includes(key)) return 'Interviewer & Trainer';
    return roles.find(item => item.toLowerCase() === key) ?? role;
}
const positions=['trainee','paramedic','co_asst','general_practitioner','specialist'];
const divisions=['Medis','Executive','Secretary','Human Capital','Disciplinary Committee','Human Resource','General Affair','Medical Affair','Forensic'];
const base='/dashboard/user-management';
const documentLabels:Record<string,string>={file_ktp:'KTP',file_sim:'SIM',file_kta:'KTA',file_skb:'SKB',
    file_kontrak_kerja:'Kontrak Kerja',sertifikat_heli:'Sertifikat Heli',sertifikat_operasi:'Sertifikat Operasi',
    sertifikat_operasi_plastik:'Operasi Plastik',sertifikat_operasi_kecil:'Operasi Kecil',
    sertifikat_operasi_besar:'Operasi Besar',sertifikat_class_co_asst:'Class Co. Asst',
    sertifikat_class_paramedic:'Class Paramedic',sertifikat_pelatihan:'Pelatihan',file_visum:'Visum'};
const selectClass='border-border bg-background w-full rounded-lg border p-2';
const documentLabel=(doc:Account['documents'][number])=>doc.label ?? documentLabels[doc.key] ?? doc.key;
const otherFilter=(label:string)=>'other-name:'+label.trim().toLowerCase();
function exportTimestamp() {
    const date=new Date();
    const pad=(n:number)=>String(n).padStart(2,'0');
    return date.getFullYear()+'-'+pad(date.getMonth()+1)+'-'+pad(date.getDate())+'_'+pad(date.getHours())+'-'+pad(date.getMinutes())+'-'+pad(date.getSeconds());
}
function downloadUserText(filename:string, title:string, groups:{title:string;rows:Account[]}[]) {
    const sections=groups.filter(g=>g.rows.length).map(g=>g.title+'\n'+g.rows.map((a,i)=>{
        const status=!a.last_pharmacy_login ? 'Nonaktif' : a.old_pharmacy_login ? 'Nonaktif >1 bulan' : 'Aktif';
        return String(i+1).padStart(2,'0')+'. '+a.full_name+' | Login terakhir web farmasi: '+(a.last_pharmacy_login || 'Belum pernah login')+' ('+status+')';
    }).join('\n'));
    if (!sections.length) return;
    const url=URL.createObjectURL(new Blob([title+'\n\n'+sections.join('\n\n')+'\n'],{type:'text/plain;charset=utf-8'}));
    const link=document.createElement('a');link.href=url;link.download=filename;link.click();
    window.setTimeout(()=>URL.revokeObjectURL(url),1000);
}
export default function UserManagement({accounts,all,can_delete,can_recover,can_view_identity_audit,unit,current_id,identity_findings,identity_checked,duty_checked}:Props) {
    const {status}=usePage<{status?:string}>().props;
    const [search,setSearch]=useState('');
    const [searchColumn,setSearchColumn]=useState('all');
    const [documentFilter,setDocumentFilter]=useState('all');
    const [memberFilter,setMemberFilter]=useState('all');
    const [view,setView]=useState<'per_batch'|'all'>(()=>typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('view')==='all' ? 'all' : 'per_batch');
    const [auditPage,setAuditPage]=useState(0);
    const [checkingDuty,setCheckingDuty]=useState(false);
    const requestedDuty=useRef(false);
    function checkDuty() {
        setCheckingDuty(true);
        router.post(base+'/identity-duty-audits',{},{
            preserveScroll:true, onSuccess:()=>setAuditPage(0), onFinish:()=>setCheckingDuty(false)
        });
    }
    useEffect(()=>{
        const url=new URL(window.location.href);
        if (!can_view_identity_audit || requestedDuty.current || !url.searchParams.has('check_identity_duty')) return;
        requestedDuty.current=true;
        url.searchParams.delete('check_identity_duty');
        window.history.replaceState(window.history.state,'',url);
        checkDuty();
    },[can_view_identity_audit]);
    const [editing,setEditing]=useState<Account|'new'|null>(null);
    const [action,setAction]=useState<{account:Account;kind:'resign'|'reactivate'|'verify_documents'|'clear_medical_code'}|null>(null);
    const [reason,setReason]=useState('');
    const [recovering,setRecovering]=useState<{account:Account;doc:Account['documents'][number]}|null>(null);
    const [deleting,setDeleting]=useState<Account|null>(null);
    const deletion=useForm({pin:'',reason:''});
    const blank={full_name:'',position:'trainee',role:'Staff',division:'Medis',unit_code:unit,batch:'',citizen_id:'',
        no_hp_ic:'',jenis_kelamin:'',tanggal_lahir_ic:'',can_view_all_units:false,new_pin:'',
        tanggal_naik_paramedic:'',tanggal_naik_co_asst:'',tanggal_naik_dokter:'',
        tanggal_naik_dokter_spesialis:'',tanggal_join_manager:''};
    const form=useForm(blank);
    function open(a:Account|'new') {
        form.setData(a==='new' ? blank : {full_name:a.full_name,position:a.position ?? 'trainee',role:roleLabel(a.role),
            division:a.division ?? 'Medis',unit_code:a.unit_code ?? 'roxwood',batch:a.batch?.toString() ?? '',
            citizen_id:a.citizen_id ?? '',no_hp_ic:a.no_hp_ic ?? '',jenis_kelamin:a.jenis_kelamin ?? '',
            tanggal_lahir_ic:a.birth ?? '',can_view_all_units:false,new_pin:'',
            tanggal_naik_paramedic:a.promotion_dates.paramedic ?? '',tanggal_naik_co_asst:a.promotion_dates.co_asst ?? '',
            tanggal_naik_dokter:a.promotion_dates.doctor ?? '',tanggal_naik_dokter_spesialis:a.promotion_dates.specialist ?? '',
            tanggal_join_manager:a.promotion_dates.manager ?? ''});
        form.clearErrors();setEditing(a);
    }
    function save() {
        const payload={...form.data,batch:form.data.batch ? Number(form.data.batch) : null,
            citizen_id:form.data.citizen_id || null,no_hp_ic:form.data.no_hp_ic || null,
            jenis_kelamin:form.data.jenis_kelamin || null,tanggal_lahir_ic:form.data.tanggal_lahir_ic || null,
            new_pin:form.data.new_pin || null,update_dates:true,
            tanggal_naik_paramedic:form.data.tanggal_naik_paramedic || null,
            tanggal_naik_co_asst:form.data.tanggal_naik_co_asst || null,
            tanggal_naik_dokter:form.data.tanggal_naik_dokter || null,
            tanggal_naik_dokter_spesialis:form.data.tanggal_naik_dokter_spesialis || null,
            tanggal_join_manager:form.data.tanggal_join_manager || null};
        router.post(editing==='new' ? base : base+'/'+(editing as Account).id+'/update',payload,{
            onSuccess:()=>{setEditing(null);form.reset();},
            onError:errors=>{form.setError(errors as Record<string,string>);}});
    }
    const filtered=accounts.filter(a=>{
        const fields:Record<string,string>={
            name:a.full_name,position:a.position ?? '',role:a.role,division:a.division ?? '',
            docs:a.documents.map(documentLabel).join(' '),join:a.joined ?? '',
            batch:String(a.batch ?? 'Tanpa Batch'),code:a.medical_code ?? '',phone:a.no_hp_ic ?? '',
            birth:a.birth ?? '',citizen:a.citizen_id ?? '',login:a.last_pharmacy_login ?? '',
        };
        const value=searchColumn==='all' ? [...Object.values(fields),a.unit_code ?? '',a.citizen_id ?? ''].join(' ') : fields[searchColumn] ?? '';
        const matchesSearch=search.toLowerCase().trim().split(/\s+/).every(term=>value.toLowerCase().includes(term));
        return matchesSearch && (memberFilter==='all' || a.member_status===memberFilter)
            && (documentFilter==='all' || !a.documents.some(d=>d.key===documentFilter || (d.label!==null && otherFilter(d.label)===documentFilter)));
    });
    const todayParts = new Intl.DateTimeFormat('en-CA', {timeZone:'Asia/Jakarta', year:'numeric', month:'2-digit', day:'2-digit'}).formatToParts(new Date());
    const part = (key: string) => Number(todayParts.find(p => p.type===key)?.value);
    const today = Date.UTC(part('year'),part('month')-1,part('day'));
    const birthdays = accounts.filter(a=>a.active && a.birth).flatMap(a=>{
        const [year,month,day]=(a.birth ?? '').split('-').map(Number);
        if (!year || !month || !day) return [];
        function birthdayAt(y:number) {
            const last=new Date(Date.UTC(y,month,0)).getUTCDate();
            return Date.UTC(y,month-1,Math.min(day,last));
        }
        let next=birthdayAt(part('year'));
        if (next<today) next=birthdayAt(part('year')+1);
        return [{account:a,next,days:Math.round((next-today)/86400000),age:new Date(next).getUTCFullYear()-year}];
    }).sort((a,b)=>a.next-b.next || a.account.full_name.localeCompare(b.account.full_name));
    const birthdayDate = (value:number) => new Intl.DateTimeFormat('id-ID',{weekday:'long',day:'numeric',month:'long',year:'numeric',timeZone:'UTC'}).format(value);
    const field=(key: 'full_name'|'batch'|'citizen_id'|'no_hp_ic'|'tanggal_lahir_ic'|'new_pin',label:string,type='text')=>
        <label className="grid gap-1 text-sm">{label}<Input type={type} value={form.data[key]} autoComplete={key==='new_pin' ? 'new-password' : 'off'}
            onChange={e=>form.setData(key,e.target.value)} /></label>;
    const select=(key:'position'|'role'|'division'|'unit_code'|'jenis_kelamin',label:string,options:string[])=>
        <label className="grid gap-1 text-sm">{label}<FormSelect className={nativeSelectClass(selectClass)} value={form.data[key]} disabled={key==='unit_code' && !all}
            onValueChange={selectedValue => form.setData(key,selectedValue)}>{key==='jenis_kelamin' && <option value="">Belum diisi</option>}
            {options.map(o=><option key={o} value={o}>{o}</option>)}</FormSelect></label>;
    const batches=[...new Set(accounts.map(a=>a.batch))].sort((a,b)=>(a ?? Infinity)-(b ?? Infinity));
    const otherLabels=[...new Map(accounts.flatMap(a=>a.documents.filter(d=>d.label!==null).map(d=>
        [otherFilter(d.label!),d.label!] as const))).entries()].sort((a,b)=>a[1].localeCompare(b[1]));
    function exportText(noBatch=false) {
        const groups=batches.filter(batch=>!noBatch || batch===null).map(batch=>({
            title:batch===null ? 'Tanpa Batch' : 'Batch '+batch,rows:filtered.filter(a=>a.batch===batch),
        }));
        const label=documentLabels[documentFilter] ?? otherLabels.find(([key])=>key===documentFilter)?.[1];
        const title=noBatch ? 'Tanpa Batch' : label ? 'Daftar User Belum Upload '+label : 'Daftar User';
        const suffix=label?.toLowerCase().replace(/[^a-z0-9]+/g,'_').replace(/^_|_$/g,'') || 'dokumen_lainnya';
        const prefix=noBatch ? 'tanpa_batch' : label ? 'daftar_user_belum_upload_'+suffix : 'daftar_medis';
        downloadUserText(prefix+'_'+exportTimestamp()+'.txt',title,groups);
    }
    const renderTable=(rows:Account[],showBatch=false) => <AccountTable
        key={JSON.stringify([search,searchColumn,memberFilter,documentFilter,showBatch])}
        rows={rows} showBatch={showBatch} renderRow={a=><TableRow key={a.id} className="border-border border-b">
                <TableCell className="whitespace-nowrap p-2">{a.full_name}</TableCell>
                {showBatch && <TableCell className="whitespace-nowrap p-2">{a.batch===null ? 'Tanpa Batch' : 'Batch '+a.batch}</TableCell>}
                <TableCell className="whitespace-nowrap p-2">{a.medical_code || '—'}</TableCell>
                <TableCell className="p-2">{a.position ?? '—'}</TableCell>
                <TableCell className="p-2">{roleLabel(a.role)}</TableCell><TableCell className="p-2">{a.division ?? '—'}</TableCell><TableCell className="p-2">{a.unit_code ?? 'roxwood'}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{a.joined ?? '—'}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{a.birth ?? '—'}</TableCell>
                <TableCell className="whitespace-nowrap p-2">{a.last_pharmacy_login ?? 'Belum pernah login'}
                    <p className="text-muted-foreground text-xs">{!a.last_pharmacy_login ? 'Nonaktif' : a.old_pharmacy_login ? 'Nonaktif >1 bulan' : 'Aktif'}</p></TableCell>
                <TableCell className="whitespace-nowrap p-2">{a.no_hp_ic || '—'}</TableCell>
                <TableCell className="p-2"><Badge variant={a.active && a.verified ? 'secondary' : 'outline'}>{!a.verified ? 'Belum verifikasi' : a.active ? 'Aktif' : 'Nonaktif'}</Badge></TableCell>
                <TableCell className="min-w-40 p-2"><div className="flex flex-wrap gap-1">{a.documents.length ? a.documents.map(doc=>
                    doc.available ? <a key={doc.key} href={base+'/'+a.id+'/documents/'+encodeURIComponent(doc.key)} target="_blank" rel="noreferrer"
                        className={a.documents_verified ? 'rounded-full bg-emerald-100 px-2 py-1 text-xs text-emerald-800' : 'rounded-full bg-amber-100 px-2 py-1 text-xs text-amber-900'}
                        title={a.documents_verified ? 'Dokumen terverifikasi' : 'Dokumen perlu diperiksa'}>{documentLabel(doc)}{doc.recovered ? ' · dipulihkan' : ''}</a>
                        : can_recover ? <Button variant="ghost" key={doc.key} type="button" onClick={()=>setRecovering({account:a,doc})}
                            className="h-auto min-w-0 justify-start whitespace-normal p-0 text-muted-foreground rounded-full border px-2 py-1 text-xs hover:text-primary">{documentLabel(doc)} · pulihkan</Button>
                        : <span key={doc.key} className="text-muted-foreground rounded-full border px-2 py-1 text-xs">{documentLabel(doc)} · tidak tersedia</span>) : '—'}</div></TableCell><TableCell className="p-2"><div className="flex gap-2">
                    <Button variant="outline" disabled={!a.can_edit} onClick={()=>open(a)}>Edit</Button>
                    <Button variant="outline" disabled={!a.can_edit} onClick={()=>{setReason('');setAction({account:a,kind:a.active ? 'resign' : 'reactivate'});}}>
                        {a.active ? 'Resign' : 'Aktifkan'}</Button>
                    <Button variant="outline" disabled={!a.can_edit} onClick={()=>{setReason('');setAction({account:a,kind:'verify_documents'});}}>Verifikasi Dokumen</Button>
                    {can_delete && !a.protected && a.medical_code && <Button variant="outline" onClick={()=>{setReason('');setAction({account:a,kind:'clear_medical_code'});}}>Hapus Kode Medis</Button>}
                    {can_delete && !a.protected && <Button variant="outline" disabled={a.id===current_id} onClick={()=>{deletion.reset();deletion.clearErrors();setDeleting(a);}}>Hapus</Button>}
                </div></TableCell></TableRow>} />;
    return <><Head title="User Management" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">User Management</h1>
            <p className="text-muted-foreground text-sm">Kelola akun, jabatan, dan status pengguna.</p></div>
            <div className="flex flex-wrap gap-2"><a className={buttonVariants({variant:'outline'})} href={base+'/export?view=per_batch'} download>Export Per Batch</a>
            <a className={buttonVariants({variant:'outline'})} href={base+'/export?view=all'} download>Export Semua User</a>
            <a className={buttonVariants({variant:'outline'})} href={base+'/export?view=per_batch&source=ems2'} download>Export EMS2 Per Batch</a>
            <a className={buttonVariants({variant:'outline'})} href={base+'/export?view=all&source=ems2'} download>Export Semua EMS2</a>
            <Button onClick={()=>open('new')}>Tambah Akun</Button></div></header>
        <section className="grid grid-cols-2 gap-3 lg:grid-cols-4" aria-label="Ringkasan Total">
            {[
                ['Total User',accounts.length],
                ['Aktif',accounts.filter(a=>a.active).length],
                ['Non-Aktif/Resign',accounts.filter(a=>!a.active).length],
                ['Jumlah Batch',batches.length],
            ].map(([label,value])=><Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p>
                <p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}
        </section>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        {can_view_identity_audit && <Card id="identity-audit"><CardContent className="space-y-3"><div><h2 className="font-semibold">Validasi Identitas Medis</h2>
            <p className="text-muted-foreground text-sm">Perbandingan identitas Medical Center dan jam kerja dengan akun farmasi.</p></div>
            <div className="flex flex-wrap items-center gap-2">
                <Button variant="outline" disabled={checkingDuty} onClick={checkDuty}>{checkingDuty ? 'Memeriksa jam kerja…' : 'Periksa Jam Kerja'}</Button>
                <span className="text-muted-foreground text-sm">{duty_checked ? 'Jam kerja diperiksa '+duty_checked : 'Jam kerja belum diperiksa.'}</span>
            </div>
            <div className="flex flex-wrap items-center gap-2"><Badge variant="secondary">{identity_findings.length} temuan</Badge>
                <span className="text-muted-foreground text-sm">{identity_checked ? 'Cache terakhir ditarik '+identity_checked : 'Cache Medical Center belum tersedia.'}</span></div>
            {!!identity_findings.length && <><div className="min-w-0"><Table className="w-full text-left text-sm">
                <TableHeader><TableRow>{['Sumber','Nama Medis','Staff ID','Citizen ID Sumber','Nama Akun','Citizen ID Akun','Temuan','Tindakan'].map(h=>
                    <TableHead key={h} className="border-border whitespace-nowrap border-b p-2">{h}</TableHead>)}</TableRow></TableHeader>
                <TableBody>{identity_findings.slice(auditPage*25,auditPage*25+25).map((f,i)=><TableRow key={i} className="border-border border-b">
                    {[f.source,f.remote_name,f.staff_id,f.remote_citizen_id,f.account_name,f.citizen_id,f.finding,f.action].map((v,j)=><TableCell key={j} className="min-w-32 p-2">{v ?? '—'}</TableCell>)}
                </TableRow>)}</TableBody></Table></div>
                <div className="flex items-center gap-2"><Button variant="outline" disabled={!auditPage} onClick={()=>setAuditPage(auditPage-1)}>Sebelumnya</Button>
                    <span className="text-sm">{auditPage+1} / {Math.ceil(identity_findings.length/25)}</span>
                    <Button variant="outline" disabled={(auditPage+1)*25>=identity_findings.length} onClick={()=>setAuditPage(auditPage+1)}>Berikutnya</Button></div></>}
        </CardContent></Card>}
        <div className="grid gap-4 lg:grid-cols-2">
            {[{title:'Ulang Tahun Hari Ini',items:birthdays.filter(b=>b.days===0)},
              {title:'Ulang Tahun Terdekat',items:birthdays.filter(b=>b.days>0).slice(0,8)}].map(({title,items})=>
                <Card key={title}><CardContent className="space-y-3"><h2 className="font-semibold">{title}</h2>
                    {items.length ? items.map(b=><div key={b.account.id} className="border-border flex flex-wrap items-center gap-2 rounded-xl border p-3">
                        <div className="grow"><p className="font-medium">{b.account.full_name}</p>
                            <p className="text-muted-foreground text-sm">{b.account.position ?? '—'} · {b.account.division ?? '—'}</p>
                            <p className="text-muted-foreground text-sm">{birthdayDate(b.next)}</p></div>
                        <Badge variant="secondary">{b.days===0 ? 'Hari ini' : 'Sisa '+b.days+' hari'} · {b.age} tahun</Badge>
                    </div>) : <p className="text-muted-foreground text-sm">Belum ada data ulang tahun.</p>}
                </CardContent></Card>)}
        </div>
        <Card><CardContent className="space-y-4"><h2 className="font-semibold">Daftar User</h2>
            <div className="flex flex-wrap gap-2">
                <FormSelect aria-label="Filter dokumen" className={nativeSelectClass(selectClass+' sm:w-auto')} value={documentFilter} onValueChange={selectedValue => {setDocumentFilter(selectedValue);}}>
                    <option value="all">Semua Dokumen</option>
                    {['file_ktp','file_sim','file_kta','file_skb','sertifikat_heli','sertifikat_operasi'].map(key=>
                        <option key={key} value={key}>Belum Upload {documentLabels[key]}</option>)}
                    {otherLabels.map(([key,label])=><option key={key} value={key}>Belum Upload {label}</option>)}
                </FormSelect>
                <FormSelect aria-label="Status anggota" className={nativeSelectClass(selectClass+' sm:w-auto')} value={memberFilter} onValueChange={selectedValue => {setMemberFilter(selectedValue);}}>
                    {[['all','Semua Anggota'],['active','Anggota Aktif'],['cuti','Anggota Cuti'],['resign','Anggota Resign']].map(([key,label])=><option key={key} value={key}>{label}</option>)}
                </FormSelect>
                <FormSelect aria-label="Kolom pencarian" className={nativeSelectClass(selectClass+' sm:w-auto')} value={searchColumn} onValueChange={selectedValue => {setSearchColumn(selectedValue);}}>
                    {[['all','Semua Kolom'],['name','Nama'],['position','Jabatan'],['role','Role'],['division','Division'],['docs','Dokumen'],['join','Tanggal Join'],['batch','Batch'],['code','Kode Medis'],['phone','No HP IC'],['birth','Tanggal Lahir IC'],['citizen','Citizen ID'],['login','Login Terakhir Farmasi']].map(([key,label])=><option key={key} value={key}>{label}</option>)}
                </FormSelect>
                <Input className="sm:max-w-sm" placeholder="Cari pengguna..." value={search}
                    onChange={e=>{setSearch(e.target.value);}} />
                <Button variant="outline" onClick={()=>{setSearch('');setSearchColumn('all');setDocumentFilter('all');setMemberFilter('all');}}>Clear</Button>
                <Button variant="outline" disabled={!filtered.length} onClick={()=>exportText()}>Export Teks</Button>
            </div>
            <div className="flex flex-wrap gap-2">
                {([['per_batch','Per Batch'],['all','Semua']] as const).map(([value,label])=>
                    <Button key={value} variant={view===value ? 'default' : 'outline'} onClick={()=>{
                        setView(value);
                        const url=new URL(window.location.href);url.searchParams.set('view',value);
                        window.history.replaceState(window.history.state,'',url);
                    }}>{label}</Button>)}
            </div>
            {view==='per_batch' ? batches.map(batch=>{
                const rows=filtered.filter(a=>a.batch===batch);
                return rows.length ? <section key={batch ?? 'none'} className="border-border space-y-2 rounded-xl border p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2"><h3 className="font-semibold">{batch===null ? 'Tanpa Batch' : 'Batch '+batch} <span className="text-muted-foreground text-sm">({rows.length} user)</span></h3>
                        {batch===null && <Button variant="outline" onClick={()=>exportText(true)}>Export Tanpa Batch</Button>}</div>
                    {renderTable(rows)}
                </section> : null;
            }) : <>
                {renderTable(filtered,true)}
            </>}
            {!filtered.length && <p className="text-muted-foreground text-sm">Tidak ada pengguna yang sesuai.</p>}
        </CardContent></Card>
        <Dialog open={!!editing} onOpenChange={o=>{if(!o)setEditing(null);}}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader><DialogTitle>{editing==='new' ? 'Tambah Akun' : 'Edit Akun'}</DialogTitle>
                <DialogDescription>PIN baru wajib untuk akun baru dan opsional saat mengedit.</DialogDescription></DialogHeader>
            <form onSubmit={e=>{e.preventDefault();save();}} className="space-y-4">
                <div className="grid gap-3 sm:grid-cols-2">{field('full_name','Nama Lengkap')}{select('position','Jabatan',positions)}
                    {select('role','Level akses',can_delete ? roles : roles.filter(role=>!['Director','Vice Director'].includes(role)))}{select('division','Divisi',divisions)}{select('unit_code','Unit',['roxwood','alta'])}
                    {field('batch','Batch','number')}{field('citizen_id','Citizen ID')}{field('no_hp_ic','Nomor HP')}
                    {select('jenis_kelamin','Jenis Kelamin',['Laki-laki','Perempuan'])}{field('tanggal_lahir_ic','Tanggal Lahir','date')}
                    {field('new_pin','PIN Baru','password')}</div>
                <h3 className="font-semibold">Riwayat Tanggal Kenaikan</h3>
                <div className="grid gap-3 sm:grid-cols-2">{([
                    ['tanggal_naik_paramedic','Tanggal Naik ke Paramedic'],['tanggal_naik_co_asst','Tanggal Naik ke Co. Asst'],
                    ['tanggal_naik_dokter','Tanggal Naik ke Dokter'],['tanggal_naik_dokter_spesialis','Tanggal Naik ke Dokter Spesialis'],
                    ['tanggal_join_manager','Tanggal Join Manager']
                ] as const).map(([key,label])=><label key={key} className="grid gap-1 text-sm">{label}
                    <Input type="date" value={form.data[key]} onChange={e=>form.setData(key,e.target.value)} /></label>)}</div>
                
                {Object.values(form.errors).map((e,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <DialogFooter><Button type="submit">Simpan</Button></DialogFooter>
            </form></DialogContent></Dialog>
        <Dialog open={!!action} onOpenChange={o=>{if(!o)setAction(null);}}><DialogContent>
            <DialogHeader><DialogTitle>{action?.kind==='resign' ? 'Resign Akun' : action?.kind==='reactivate' ? 'Aktifkan Akun' : action?.kind==='clear_medical_code' ? 'Hapus Kode Medis' : 'Verifikasi Dokumen'}</DialogTitle>
                <DialogDescription>{action?.account.full_name}. {action?.kind==='verify_documents' ? 'Pastikan dokumen telah diperiksa sebelum melanjutkan.' : action?.kind==='clear_medical_code' ? 'Kode medis akan dikosongkan agar dapat dibuat ulang.' : 'Konfirmasi perubahan status akun.'}</DialogDescription></DialogHeader>
            <form onSubmit={e=>{e.preventDefault();if(action)router.post(base+'/'+action.account.id+'/lifecycle',{action:action.kind,reason:reason || null},
                {onSuccess:()=>setAction(null)});}} className="space-y-3">
                {action?.kind==='resign' && <label className="grid gap-1 text-sm">Alasan<Input required value={reason} onChange={e=>setReason(e.target.value)} /></label>}
                <DialogFooter><Button type="submit">Konfirmasi</Button></DialogFooter>
            </form></DialogContent></Dialog>
        {recovering && <RecoverDocumentDialog account={recovering.account} doc={recovering.doc} close={()=>setRecovering(null)} />}
        <Dialog open={!!deleting} onOpenChange={o=>{if(!o)setDeleting(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Delete Account</DialogTitle>
                <DialogDescription>Akun {deleting?.full_name} akan dihapus permanen jika tidak memiliki riwayat terkait.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(deleting)deletion.post(base+'/'+deleting.id+'/delete',{
                onSuccess:()=>{setDeleting(null);deletion.reset();}});}}>
                <label className="grid gap-1 text-sm">Alasan<Input required minLength={3} value={deletion.data.reason} onChange={e=>deletion.setData('reason',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">PIN Anda<Input required type="password" inputMode="numeric" pattern="[0-9]{4}" autoComplete="current-password"
                    value={deletion.data.pin} onChange={e=>deletion.setData('pin',e.target.value)} /></label>
                {Object.values(deletion.errors).map((e,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <DialogFooter><Button type="submit" variant="destructive" disabled={deletion.processing}>Hapus Permanen</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}

function RecoverDocumentDialog({account,doc,close}:{account:Account;doc:Account['documents'][number];close:()=>void}) {
    const form=useForm({file:null as File|null,reason:''});
    return <Dialog open onOpenChange={open=>{if(!open)close();}}><DialogContent>
        <DialogHeader><DialogTitle>Pulihkan Dokumen</DialogTitle>
            <DialogDescription>{account.full_name} · {documentLabel(doc)}. Unggah foto dari arsip yang telah diperiksa.</DialogDescription></DialogHeader>
        <form className="space-y-3" onSubmit={e=>{e.preventDefault();form.post(base+'/'+account.id+'/documents/'+encodeURIComponent(doc.key)+'/recover',{
            forceFormData:true,onSuccess:close,
        });}}>
            <label className="grid gap-1 text-sm">Foto dokumen<Input type="file" accept="image/*" required
                onChange={e=>form.setData('file',e.target.files?.[0] ?? null)} /></label>
            <label className="grid gap-1 text-sm">Keterangan dan asal berkas<Textarea required maxLength={500}
                value={form.data.reason} onChange={e=>form.setData('reason',e.target.value)} /></label>
            {Object.values(form.errors).map((error,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(error)}</p>)}
            <DialogFooter><Button type="submit" disabled={form.processing}>Simpan Pemulihan</Button></DialogFooter>
        </form>
    </DialogContent></Dialog>;
}

function AccountTable({rows,showBatch,renderRow}:{rows:Account[];showBatch:boolean;renderRow:(a:Account)=>ReactNode}) {
    const list = useTableView(rows,{
        Nama:a=>a.full_name,Batch:a=>a.batch,'Kode Medis':a=>a.medical_code,Jabatan:a=>a.position,
        Role:a=>roleLabel(a.role),Divisi:a=>a.division,Unit:a=>a.unit_code ?? 'roxwood',
        'Tanggal Join':a=>a.joined,'Tanggal Lahir IC':a=>a.birth,'Login Terakhir Farmasi':a=>a.last_pharmacy_login,
        'No HP IC':a=>a.no_hp_ic,Status:a=>!a.verified?'Belum verifikasi':a.active?'Aktif':'Nonaktif',
        Dokumen:a=>a.documents.map(documentLabel).join(' '),
    },25,{key:'Nama',descending:false});
    const headers=['Nama',...(showBatch ? ['Batch'] : []),'Kode Medis','Jabatan','Role','Divisi','Unit','Tanggal Join',
        'Tanggal Lahir IC','Login Terakhir Farmasi','No HP IC','Status','Dokumen','Aksi'];
    return <div className="min-w-0 space-y-3">
        {(showBatch || rows.length>10) && <TablePagination {...list} />}
        <Table className="w-full text-left text-sm"><TableHeader><TableRow>
            {headers.map(label=><SortHeading key={label} label={label} column={label==='Aksi'?undefined:label} sort={list.sort} onSort={list.changeSort}/>)}
        </TableRow></TableHeader><TableBody>{list.rows.map(renderRow)}</TableBody></Table>
    </div>;
}
