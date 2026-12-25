import { ArrowUp as SortArrowUp, ArrowDown as SortArrowDown, ArrowUpDown as SortArrowUpDown } from 'lucide-react';
import { PageSizeSelect } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Candidate={id:number;name:string;status:string;test_score:number|null;interview_score:string|null;confidence:string|null;
    combined_score:number|null;combined_preview:boolean;decision_actor:string|null;decision_at:string|null;decision_revised:boolean;interviewer:string|null;result:string|null;reason:string|null;batch:number|null;created:string;locked:boolean;reviewers:{id:number;name:string}[]};
type ListFilters={range:string;from:string|null;to:string|null;batch:number;search:string;status:string;per_page:number;sort:string;direction:string;page:number};
type Props={filters:ListFilters;total:number;candidates:Candidate[];portal:{open:boolean;message:string|null;batch:number};track:string;available_batches:number[];can_manage_portal:boolean;can_manage_decisions:boolean;can_delete:boolean;can_manage_sessions:boolean;can_interview:boolean;can_finish_interview:boolean};
const selectClass='border-border bg-background w-full rounded-lg border p-2';
const statusLabels:Record<string,string>={ai_completed:'Menunggu',interview:'Interview',final_review:'Final Review',accepted:'Diterima',rejected:'Ditolak'};
const decisionLabels:Record<string,string>={recommended:'Direkomendasikan',not_recommended:'Tidak Direkomendasikan',follow_up_required:'Perlu Tindak Lanjut',lolos:'Lolos',tidak_lolos:'Tidak Lolos',proceed:'Lanjut Interview',reject:'Ditolak Sistem'};
export default function RecruitmentCandidates({candidates,portal,track,available_batches,can_manage_portal,can_manage_decisions,can_delete,can_manage_sessions,can_interview,can_finish_interview,filters,total}:Props) {
    const assistant=track==='assistant_manager';
    const base=assistant ? '/dashboard/assistant-manager-candidates' : '/dashboard/candidates';
    const title=assistant ? 'Assistant Manager Candidates' : 'Recruitment Candidates';
    const pageInfo = usePage<{status?:string}>();
    const {status} = pageInfo.props;
    const flags = new URLSearchParams(pageInfo.url.split('?')[1]);
    const overrideErrors = new Map([
        ['reason', 'Alasan perubahan wajib diisi.'], ['target', 'Target hasil perubahan tidak valid.'],
        ['position', 'Posisi rekomendasi wajib dipilih.'], ['batch', 'Batch wajib diisi dengan angka 1 sampai 26.'],
        ['missing', 'Data keputusan kandidat tidak ditemukan.'], ['state', 'Status kandidat tidak valid untuk diubah.'],
        ['unknown', 'Gagal mengubah hasil kandidat.'],
    ]);
    const legacyError = flags.get('delete_error') === '1' ? 'Gagal menghapus permanen data kandidat.'
        : flags.get('interview_refresh_error') === '1' ? 'Gagal memperbarui hasil interview. Periksa jumlah sesi dan status kandidat.'
        : overrideErrors.get(flags.get('override_error') ?? '');
    const legacyMessage = flags.get('recruitment_settings_saved') === '1' ? 'Pengaturan rekrutmen disimpan.'
        : flags.get('override_success') === '1' ? 'Hasil kandidat diubah dari tidak lolos menjadi lolos.'
        : new Map([
            ['deleted', 'Sesi dihapus, nilai dihitung ulang dan kandidat kembali ke tahap interview.'],
            ['reset', 'Jawaban, skor dan nama interviewer dihapus. Kandidat siap dinilai ulang.'],
            ['recalculated', 'Nilai dihitung ulang dari sesi interviewer yang tersisa.'],
        ]).get(flags.get('interview_refresh') ?? '');
    const [search,setSearch]=useState(filters.search);
    const [filter,setFilter]=useState(filters.status);
    const [batch,setBatch]=useState(String(filters.batch || ''));
    const [range,setRange]=useState(filters.range);
    const [from,setFrom]=useState(filters.from ?? '');
    const [to,setTo]=useState(filters.to ?? '');
    const page=filters.page;
    function params(values:ListFilters, targetPage=1) {
        const query:Record<string,string>={sort:values.sort,direction:values.direction,per_page:String(values.per_page),range:values.range,page:String(targetPage),batch:String(values.batch)};
        if (values.search.trim()) query.search=values.search.trim();
        if (values.status) query.status=values.status;
        if (values.range==='custom' && values.from && values.to) { query.from=values.from; query.to=values.to; }
        return query;
    }
    function apply() {
        if (range==='custom' && (!from || !to || from>to)) return;
        router.get(base,params({...filters,range,from,to,batch:Number(batch || 0),search,status:filter,page:1}));
    }
    function go(target:number) { router.get(base,params(filters,target)); }
    const exportParams=new URLSearchParams(params(filters));
    for (const key of ['page','sort','direction','per_page']) exportParams.delete(key);
    const columns = [
        ...(assistant ? [['batch','Pendaftaran']] : []), ['name','Nama'], ['status','Status'], ['test','Skor Tes'],
        ['interview','Skor Interview HR'], ['confidence','Confidence'], ['combined','Skor Gabungan'],
        ['interviewer','Interviewer'], ['result','Hasil'],
    ];
    function orderBy(sort:string) {
        const direction = filters.sort===sort && filters.direction==='asc' ? 'desc' : 'asc';
        router.get(base,params({...filters,sort,direction}),{preserveScroll:true});
    }
    if (!filters.batch) exportParams.delete('batch');
    const [settings,setSettings]=useState(false);
    const [override,setOverride]=useState<Candidate|null>(null);
    const [deleting,setDeleting]=useState<Candidate|null>(null);
    const [refreshing,setRefreshing]=useState<Candidate|null>(null);
    const [finishing,setFinishing]=useState<Candidate|null>(null);
    const finish=useForm({action:'finish'});
    const [reviewer,setReviewer]=useState('');
    const refresh=useForm({refresh_interview_result:'1',applicant_id:0,interviewer_id:null as number|null});
    const deletion=useForm({reason:'',confirm_id:0});
    const portalForm=useForm({open:portal.open,message:portal.message ?? '',batch:portal.batch});
    const decision=useForm({reason:'',position:'trainee',batch:1,pin:''});
    function act(c:Candidate,action:string) {
        const path=assistant ? base : '/dashboard/candidates';
        if(confirm('Perbarui tahap kandidat ini?')) router.post(path+'/'+c.id+'/decision',{action});
    }
    return <><Head title={title} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">{title}</h1>
            <p className="text-muted-foreground text-sm">Daftar dan hasil penilaian kandidat rekrutmen.</p></div>
            <div className="flex flex-wrap gap-2">{can_finish_interview && (range!=='custom' || (from && to && from<=to)) &&
                <a className={buttonVariants({variant:'outline'})} href={base+'/export?'+exportParams.toString()} download>Export Excel</a>}
            {can_manage_portal && <Button variant="outline" onClick={()=>{portalForm.setData({open:portal.open,message:portal.message ?? '',batch:portal.batch});portalForm.clearErrors();setSettings(true);}}>Recruitment Settings</Button>}</div></header>
        {!status && (legacyError || legacyMessage) && <p role={legacyError ? 'alert' : 'status'} className={legacyError ? 'text-destructive' : 'text-muted-foreground'}>
            Pesan dari tautan EMS2 — {legacyError || legacyMessage}
        </p>}
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent className="space-y-4"><form className="flex flex-wrap gap-3" onSubmit={e=>{e.preventDefault();apply();}}>
            <Input className="max-w-sm" maxLength={100} placeholder="Cari kandidat..." value={search} onChange={e=>{setSearch(e.target.value);}} />
            <FormSelect className={nativeSelectClass(selectClass+' w-auto')} value={filter} onValueChange={selectedValue => {setFilter(selectedValue);}}>
                <option value="">Semua status</option>{['submitted','ai_test','ai_completed','interview','final_review','accepted','rejected'].map(s=><option key={s}>{s}</option>)}</FormSelect>
            <FormSelect className={nativeSelectClass(selectClass+' w-auto')} value={range} onValueChange={selectedValue => {setRange(selectedValue);}}>
                <option value="all">Semua waktu</option>{['3 Minggu Lalu','2 Minggu Lalu','Minggu Lalu','Minggu Ini'].map((label,i)=><option key={label} value={i+1}>{label}</option>)}<option value="custom">Rentang tanggal</option></FormSelect>
            {assistant && <label className="grid gap-1 text-sm">Periode Pendaftaran
                <FormSelect className={nativeSelectClass(selectClass)} value={batch} onValueChange={selectedValue => setBatch(selectedValue)}>
                    <option value="">Semua Pendaftaran</option>
                    {available_batches.map(n=><option key={n} value={n}>Pendaftaran {n}{n===portal.batch?' (Aktif)':''}</option>)}
                </FormSelect>
            </label>}
            {range==='custom' && <><Input className="w-auto" type="date" value={from} onChange={e=>{setFrom(e.target.value);}} />
                <Input className="w-auto" type="date" min={from} value={to} onChange={e=>{setTo(e.target.value);}} /></>}
            <Button type="submit" disabled={range==='custom' && (!from || !to || from>to)}>Cari</Button>
        </form>
        <div className="flex flex-wrap items-center gap-3 text-sm">
            Tampilkan <PageSizeSelect value={filters.per_page} onChange={per_page=>router.get(base,params({...filters,per_page}),{preserveScroll:true})}/> kandidat
            {filters.sort!=='recent' && <Button variant="outline" onClick={()=>router.get(base,params({...filters,sort:'recent',direction:'desc'}),{preserveScroll:true})}>Urutan awal</Button>}
        </div>
        <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
            <TableHead>#</TableHead>
            {columns.map(([key,label])=><TableHead key={key} aria-sort={filters.sort===key ? filters.direction==='asc'?'ascending':'descending':'none'}>
                <Button type="button" variant="ghost" onClick={()=>orderBy(key)}>{label} {filters.sort===key ? filters.direction==='asc'?<SortArrowUp aria-hidden className="size-3.5 opacity-70" />:<SortArrowDown aria-hidden className="size-3.5 opacity-70" />:<SortArrowUpDown aria-hidden className="size-3.5 opacity-70" />}</Button>
            </TableHead>)}<TableHead>Aksi</TableHead></TableRow></TableHeader>
            <TableBody>{!candidates.length && <TableRow><TableCell colSpan={columns.length+2}>Tidak ada kandidat yang sesuai.</TableCell></TableRow>}
            {candidates.map((c,index)=><TableRow key={c.id} className="border-border border-b">
                <TableCell>{(page-1)*filters.per_page+index+1}</TableCell>
                {assistant && <TableCell className="whitespace-nowrap p-2">{c.batch!==null ? <Badge variant="secondary">Pendaftaran {c.batch}</Badge> : '—'}</TableCell>}
                <TableCell className="whitespace-nowrap p-2 font-medium"><Link className="text-primary hover:underline" href={`/dashboard/candidate-details/${c.id}`}>{c.name}</Link>
                    <div className="text-muted-foreground text-xs">Daftar: {c.created.slice(0,10)}</div></TableCell>
                <TableCell className="p-2"><Badge variant="secondary">{statusLabels[c.status] ?? c.status}</Badge></TableCell><TableCell className="p-2">{c.test_score ?? '—'}</TableCell>
                <TableCell className="p-2">{c.interview_score ?? '—'}</TableCell><TableCell className="p-2">{c.confidence ?? '—'}</TableCell>
                <TableCell className="p-2 font-semibold">{c.combined_score ?? '—'}
                    {c.combined_preview && <div className="text-muted-foreground text-xs font-normal">Preview — belum dikunci</div>}</TableCell>
                <TableCell className="p-2">{c.interviewer ?? '—'}{c.reviewers.length>1 && <div className="text-muted-foreground text-xs">({c.reviewers.length} Orang)</div>}</TableCell>
                <TableCell className="p-2">{c.result ? decisionLabels[c.result] ?? c.result : '—'}
                    {!assistant && c.decision_actor && c.decision_at && <div className="text-muted-foreground text-xs">{c.decision_revised?'Diubah':'Diputuskan'} oleh {c.decision_actor} pada {c.decision_at}</div>}</TableCell>
                <TableCell className="p-2"><div className="flex gap-2">
                    {can_delete && <Button variant="outline" onClick={()=>{deletion.reset();deletion.clearErrors();setDeleting(c);}}>Hapus</Button>}
                    {can_manage_decisions && !assistant && (c.result==='tidak_lolos' || c.result==='lolos') && <Button variant="outline" onClick={()=>{decision.reset();decision.clearErrors();setOverride(c);}}>Ubah Hasil</Button>}
                    {can_finish_interview && c.status==='ai_completed' && <><Button variant="outline" onClick={()=>act(c,'proceed')}>Lanjut</Button>
                        <Button variant="destructive" onClick={()=>act(c,'reject')}>Tolak</Button></>}
                    {can_interview && c.status==='interview' && <Button variant="outline" onClick={()=>router.visit(`/dashboard/candidate-interviews/${c.id}`)}>Interview</Button>}
                    {can_finish_interview && ['final_review','accepted','rejected'].includes(c.status) && <Link className={buttonVariants({variant:'outline'})} href={`/dashboard/candidate-decisions/${c.id}`}>Keputusan</Link>}
                    {can_manage_sessions && !assistant && ['interview','final_review'].includes(c.status) && c.reviewers.length > 0 && !c.result &&
                        <Button variant="outline" onClick={()=>{setReviewer('');refresh.clearErrors();setRefreshing(c);}}>Kelola Sesi</Button>}
                    {can_finish_interview && c.status==='interview' && <Button variant="outline" onClick={()=>{finish.clearErrors();setFinishing(c);}}>Selesaikan</Button>}
                </div></TableCell></TableRow>)}</TableBody></Table></div>
            <div className="flex flex-wrap items-center gap-3"><Button variant="outline" disabled={page<=1} onClick={()=>go(page-1)}>Sebelumnya</Button>
                <span className="text-sm">{page} / {Math.max(1,Math.ceil(total/filters.per_page))} · {total} kandidat</span>
                <Button variant="outline" disabled={page*filters.per_page>=total} onClick={()=>go(page+1)}>Berikutnya</Button></div>
        </CardContent></Card>
        <Dialog open={!!finishing} onOpenChange={open=>{if(!open)setFinishing(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Selesaikan Interview</DialogTitle><DialogDescription>
                Hasil interview {finishing?.name} akan dihitung dan dikunci untuk review akhir. Diperlukan penilaian minimal dua interviewer.
            </DialogDescription></DialogHeader>
            <form className="grid gap-4" onSubmit={e=>{e.preventDefault();if(finishing)finish.post(base+'/'+finishing.id+'/decision',{onSuccess:()=>setFinishing(null)});}}>
                {Object.values(finish.errors).map((error,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(error)}</p>)}
                <DialogFooter><Button type="button" variant="outline" onClick={()=>setFinishing(null)}>Batal</Button>
                    <Button type="submit" disabled={finish.processing}>Selesaikan</Button></DialogFooter>
            </form>
        </DialogContent></Dialog>
        <Dialog open={!!refreshing} onOpenChange={open=>{if(!open)setRefreshing(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Kelola Sesi Interview</DialogTitle><DialogDescription>
                {refreshing?.reviewers.length === 1 ? `Reset jawaban dan skor interview ${refreshing.name} agar sesi dapat diulang.` : `Hapus satu sesi interviewer untuk ${refreshing?.name} dan hitung ulang hasilnya.`}
            </DialogDescription></DialogHeader>
            <form className="grid gap-4" onSubmit={e=>{e.preventDefault();if(!refreshing || (refreshing.reviewers.length>1 && !reviewer))return;
                refresh.transform(data=>({...data,applicant_id:refreshing.id,interviewer_id:reviewer ? Number(reviewer) : null}));
                refresh.post('/dashboard/candidates.php',{onSuccess:()=>setRefreshing(null)});
            }}>
                {refreshing && refreshing.reviewers.length>1 && <label className="grid gap-1 text-sm">Interviewer
                    <FormSelect required className={nativeSelectClass(selectClass)} value={reviewer} onValueChange={selectedValue => setReviewer(selectedValue)}><option value="">Pilih sesi</option>
                        {refreshing.reviewers.map(r=><option key={r.id} value={r.id}>{r.name}</option>)}</FormSelect></label>}
                {Object.values(refresh.errors).map((error,i)=><p key={i} role="alert" className="text-destructive text-sm">{String(error)}</p>)}
                <DialogFooter><Button type="button" variant="outline" onClick={()=>setRefreshing(null)}>Batal</Button>
                    <Button type="submit" variant="destructive" disabled={refresh.processing || (!!refreshing && refreshing.reviewers.length>1 && !reviewer)}>Konfirmasi</Button></DialogFooter>
            </form>
        </DialogContent></Dialog>
        <Dialog open={settings} onOpenChange={setSettings}><DialogContent><DialogHeader><DialogTitle>Recruitment Settings</DialogTitle>
            <DialogDescription>Atur status portal dan batch pendaftaran.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();portalForm.post(base+'/portal',{onSuccess:()=>setSettings(false)});}}>
                <label className="grid gap-1 text-sm">Status<FormSelect className={nativeSelectClass(selectClass)} value={portalForm.data.open ? 'open' : 'close'}
                    onValueChange={selectedValue => portalForm.setData('open',selectedValue==='open')}><option value="open">Buka</option><option value="close">Tutup</option></FormSelect></label>
                <label className="grid gap-1 text-sm">Batch<Input type="number" min={1} max={9999} value={portalForm.data.batch}
                    onChange={e=>portalForm.setData('batch',Number(e.target.value))} /></label>
                <label className="grid gap-1 text-sm">Pesan saat ditutup<Textarea value={portalForm.data.message} onChange={e=>portalForm.setData('message',e.target.value)} /></label>
                {Object.values(portalForm.errors).map((e,i)=><p key={i} className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={portalForm.processing}>Simpan</Button></DialogFooter></form>
        </DialogContent></Dialog>
        <Dialog open={!!deleting} onOpenChange={o=>{if(!o)setDeleting(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Delete Candidate</DialogTitle><DialogDescription>Data rekrutmen {deleting?.name} dan akun tertaut akan dihapus jika akun belum memiliki data terkait.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(deleting) {
                deletion.transform(d=>({...d,confirm_id:deleting.id}));
                deletion.post('/dashboard/candidates/'+deleting.id+'/delete',{onSuccess:()=>setDeleting(null)});
            }}}>
                <label className="grid gap-1 text-sm">Alasan<Textarea required minLength={3} value={deletion.data.reason} onChange={e=>deletion.setData('reason',e.target.value)} /></label>
                {Object.values(deletion.errors).map((e,i)=><p key={i} className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" variant="destructive" disabled={deletion.processing}>Hapus Permanen</Button></DialogFooter>
            </form>
        </DialogContent></Dialog>
        <Dialog open={!!override} onOpenChange={o=>{if(!o)setOverride(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Ubah Hasil Kandidat</DialogTitle><DialogDescription>{override?.name}</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(override)decision.post(base+'/'+override.id+(override.result==='lolos'?'/override-rejection':'/override'),{onSuccess:()=>setOverride(null)});}}>
                <label className="grid gap-1 text-sm">Alasan<Textarea required value={decision.data.reason} onChange={e=>decision.setData('reason',e.target.value)} /></label>
                {override?.result!=='lolos' && <>
                <label className="grid gap-1 text-sm">Posisi<FormSelect className={nativeSelectClass(selectClass)} value={decision.data.position} onValueChange={selectedValue => decision.setData('position',selectedValue)}>
                    {['trainee','paramedic','co_asst','general_practitioner','specialist'].map(p=><option key={p}>{p}</option>)}</FormSelect></label>
                <label className="grid gap-1 text-sm">Batch<Input required type="number" min={1} max={26} value={decision.data.batch}
                    onChange={e=>decision.setData('batch',Number(e.target.value))} /></label>
                <label className="grid gap-1 text-sm">PIN akun baru<Input required type="password" inputMode="numeric" pattern="[0-9]{4}" autoComplete="new-password"
                    value={decision.data.pin} onChange={e=>decision.setData('pin',e.target.value)} /></label></>}
                {override?.result==='lolos' && <p className="text-muted-foreground text-sm">Akun tertaut akan dihapus jika belum memiliki data terkait.</p>}
                {Object.values(decision.errors).map((e,i)=><p key={i} className="text-destructive">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={decision.processing}>Simpan</Button></DialogFooter></form>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
