import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect, useMemo, useState } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Medic = { id: number; name: string; position: string | null; dpjp_major: number; dpjp_minor: number; assistant_major: number; assistant_minor: number; records: number };
type History = { id: number; record_code: string; patient_name: string; operation_type: string; operation_name: string | null; created_at: string | null; role: string };
const positions: Record<string, string> = { trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Asst', general_practitioner: 'Dokter Umum', specialist: 'Dokter Spesialis' };
type Finding={id:number;record:number;code:string;subject:string|null;source:string;severity:string;finding:string;recommendation:string|null;reference_title:string|null;reference_location:string|null;reference_url:string|null;status:string;created:string};
export default function SpecialistOperations({ medics, records, findings, source, search: appliedSearch, source_details, source_detail_user_ids, source_local_record_ids, captured_at, ai_enabled, ai_clear_count, can_validate }: {
    medics: Medic[]; records: number; findings:Finding[]; source: boolean; search: string; source_details: string[][]; source_detail_user_ids: number[]; source_local_record_ids: (number | null)[]; captured_at: string | null; ai_enabled:boolean; ai_clear_count:number; can_validate:boolean;
}) {
    const [report,setReport]=useState<Finding|null>(null);
    const [reason,setReason]=useState('');
    const [reportError,setReportError]=useState('');
    const {status}=usePage<{status?:string}>().props;
    const [search, setSearch] = useState(appliedSearch);
    useEffect(() => { setSearch(appliedSearch); }, [appliedSearch]);
    const [selected, setSelected] = useState<Medic | null>(null);
    const [history, setHistory] = useState<History[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState(false);
    useEffect(() => {
        if (!selected || source) return;
        const controller = new AbortController();
        setHistory([]); setLoading(true); setError(false);
        fetch(`/dashboard/medical-directory/${selected.id}/history`, { headers: { Accept: 'application/json' }, signal: controller.signal })
            .then(r => { if (!r.ok) throw new Error(); return r.json() as Promise<History[]>; })
            .then(setHistory).catch(() => { if (!controller.signal.aborted) setError(true); })
            .finally(() => { if (!controller.signal.aborted) setLoading(false); });
        return () => controller.abort();
    }, [selected, source]);
    const rows = useMemo(() => source ? medics : medics.filter(m => m.name.toLowerCase().includes(search.trim().toLowerCase())), [medics, search, source]);
    const major = medics.reduce((n, m) => n + m.dpjp_major + m.assistant_major, 0);
    const minor = medics.reduce((n, m) => n + m.dpjp_minor + m.assistant_minor, 0);
    return <><Head title="Specialist Operations" /><AppShell>
        <main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header><h1 className="text-2xl font-semibold tracking-tight">Specialist Operations</h1>
                <p className="text-muted-foreground text-sm">Rekap operasi yang ditangani sebagai DPJP maupun asisten. Klik nama untuk melihat rekam medis.</p></header>
            <div className="flex flex-wrap items-center gap-2">
                <Link className={buttonVariants({ variant: source ? 'outline' : 'default' })} href="/dashboard/specialist-operations?view=local">Data Lokal</Link>
                <Link className={buttonVariants({ variant: source ? 'default' : 'outline' })} href="/dashboard/specialist-operations">Snapshot EMS2</Link>
                {source && <span className="text-muted-foreground text-sm">Baca saja · {captured_at ?? 'Snapshot belum tersedia'}</span>}
            </div>
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{[['Tenaga Medis',medics.length],['Rekam Medis Terkait',records],['Operasi Mayor',major],['Operasi Minor',minor]].map(([label, value]) =>
                <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}</div>
            {status&&<p role="status">{status}</p>}
            {can_validate && <Card><CardContent className="space-y-3"><div className="flex flex-wrap items-center gap-2"><h2 className="font-semibold">Medical Record Findings</h2>
                <span className="text-muted-foreground text-sm">{findings.length} perlu diperiksa</span></div>
                <p className="text-muted-foreground text-sm">Temuan rekam medis lokal tujuh hari terakhir.</p>
                <p className="text-muted-foreground text-sm">{ai_enabled ? `Pemeriksaan AI aktif · ${ai_clear_count} tanpa temuan yang didukung rujukan.` : 'Pemeriksaan AI belum aktif atau belum terhubung di Pengaturan AI.'} Hasil memerlukan verifikasi petugas.</p>
                {findings.length===0&&<p className="text-muted-foreground text-sm">Belum ada temuan yang perlu diperiksa.</p>}
                {findings.map(f=><div key={f.id} className="space-y-2 rounded-xl border p-3">
                    <Link className="text-primary font-medium" href={'/dashboard/medical-records/'+f.record}>{f.code}</Link>
                    <p className="text-sm">{f.subject??'—'} · {f.severity} · {f.source}</p><p className="text-sm">{f.finding}</p>
                    {f.recommendation&&<p className="text-muted-foreground text-sm">{f.recommendation}</p>}
                    {f.reference_title && <p className="text-muted-foreground text-sm">Rujukan: {f.reference_url?.startsWith('https://') ? <a className="text-primary underline" href={f.reference_url} target="_blank" rel="noreferrer">{f.reference_title}</a> : f.reference_title} · {f.reference_location}</p>}
                    <div className="flex flex-wrap gap-2">
                    {f.subject && <Button size="sm" variant="outline" onClick={()=>router.post('/dashboard/specialist-operations/findings/'+f.id+'/action',{action:'notice'})}>Teguran</Button>}
                    <Button size="sm" variant="outline" onClick={()=>router.post('/dashboard/specialist-operations/findings/'+f.id+'/action',{action:'ignore'})}>Abaikan</Button>
                    </div>
                    {f.subject&&<Button size="sm" variant="outline" onClick={()=>{setReport(f);setReason('');setReportError('');}}>Kirim ke Komdis</Button>}
                </div>)}
            </CardContent></Card>}
            <Card><CardContent className="space-y-4"><div className="flex flex-wrap items-center justify-between gap-2"><h2 className="font-semibold">Daftar Rekap Operasi Medis</h2><a className={buttonVariants({variant:"outline"})} href={'/dashboard/specialist-operations/export?'+new URLSearchParams({view:source?'source':'local',search:source?appliedSearch:''})} download>Export Excel</a></div>
                <form className="flex flex-wrap gap-2" onSubmit={e=>{e.preventDefault(); if(source) router.get('/dashboard/specialist-operations',{view:'source',search});}}>
                    <Input className="min-w-0 flex-1" placeholder={source?'Cari medis, jabatan, pasien, atau nomor rekam medis':'Cari tenaga medis'} value={search} onChange={e => setSearch(e.target.value)} />
                    {source && <Button variant="outline" type="submit">Cari</Button>}
                </form>
                <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="bg-muted"><TableRow>
                    {['Tenaga Medis','DPJP Mayor','DPJP Minor','Asisten Mayor','Asisten Minor','Total DPJP','Total Asisten','Total Operasi','Rekam Medis'].map(c => <TableHead className="whitespace-nowrap p-3" key={c}>{c}</TableHead>)}
                </TableRow></TableHeader><TableBody>{rows.map(m => <TableRow key={m.id} className="border-b">
                    <TableCell className="whitespace-nowrap p-3"><Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 text-primary font-medium" onClick={() => setSelected(m)}>{m.name}</Button>
                        <p className="text-muted-foreground">{positions[m.position ?? ''] ?? m.position}</p></TableCell>
                    {[m.dpjp_major,m.dpjp_minor,m.assistant_major,m.assistant_minor,m.dpjp_major+m.dpjp_minor,m.assistant_major+m.assistant_minor,
                        m.dpjp_major+m.dpjp_minor+m.assistant_major+m.assistant_minor,
                        m.dpjp_major+m.dpjp_minor+m.assistant_major+m.assistant_minor, m.records].map((v,i) => <TableCell className="p-3" key={i}>{v}</TableCell>)}
                </TableRow>)}</TableBody></Table>{!rows.length && <p className="text-muted-foreground p-4">Tidak ada data.</p>}</div>
            </CardContent></Card>
            <Dialog open={!!report} onOpenChange={o=>{if(!o)setReport(null);}}><DialogContent>
                <DialogHeader><DialogTitle>Laporkan Temuan ke Komdis</DialogTitle><DialogDescription>{report?.code}</DialogDescription></DialogHeader>
                <form className="space-y-3" onSubmit={e=>{e.preventDefault();if(report)router.post('/dashboard/specialist-operations/findings/'+report.id+'/report',{reason},{
                    onSuccess:()=>setReport(null),onError:errors=>setReportError(String(errors.reason??'Gagal mengirim laporan.'))});}}>
                    <label className="grid gap-1 text-sm">Alasan pelaporan<Textarea required minLength={3} maxLength={2000} value={reason} onChange={e=>setReason(e.target.value)} /></label>
                    {reportError&&<p role="alert" className="text-destructive">{reportError}</p>}<Button type="submit">Kirim ke Komdis</Button>
                </form>
            </DialogContent></Dialog>
            <Dialog open={!!selected} onOpenChange={open => { if (!open) setSelected(null); }}>
                <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-4xl"><DialogHeader><DialogTitle>History Rekam Medis</DialogTitle>
                    <DialogDescription>{selected?.name}</DialogDescription></DialogHeader>
                    {!source && selected && <Link className="text-primary text-sm underline"
                        href={'/dashboard/specialist-operations/medics/'+selected.id}>Buka detail riwayat operasi</Link>}
                    {source && selected && <Link className="text-primary text-sm underline"
                        href={'/dashboard/specialist-operations/source-medics/'+selected.id}>Buka detail riwayat operasi</Link>}
                    {source ? <div className="min-w-0"><Table containerClassName="max-h-[60vh] overflow-auto" className="w-full text-left text-sm">
                        <TableHeader><TableRow>{['Tanggal Operasi','No. Rekam Medis','Peran','Jenis Operasi','Pasien / Pekerjaan'].map(h=><TableHead key={h} className="whitespace-nowrap bg-muted p-3">{h}</TableHead>)}</TableRow></TableHeader>
                        <TableBody>{source_details.map((r,index)=>({r,index})).filter(({r,index})=>source_detail_user_ids.length ? source_detail_user_ids[index]===selected?.id : r[3]===selected?.name).map(({r,index})=><TableRow key={r[0]} className="border-b">
                            {[r[1],r[2],r[5],r[6],r[7]].map((v,i)=><TableCell key={i} className="whitespace-nowrap p-3">
                                {i===1 && source_local_record_ids[index] ? <Link className="text-primary underline" href={'/dashboard/medical-records/'+source_local_record_ids[index]}>{v}</Link> : v || '—'}
                            </TableCell>)}
                        </TableRow>)}</TableBody></Table></div> : loading ? <p>Memuat data...</p> : error ? <p role="alert">Gagal memuat rekam medis.</p> :
                        <div className="space-y-2">{history.map(h => <div key={h.id} className="rounded-lg border p-3 text-sm">
                            <Link className="text-primary font-medium" href={`/dashboard/medical-records/${h.id}`}>{h.record_code}</Link>
                            <p>{h.patient_name} · {h.operation_type} · {h.role}</p><p className="text-muted-foreground">{h.operation_name} · {h.created_at}</p>
                        </div>)}{!history.length && <p>Belum ada rekam medis.</p>}</div>}
                </DialogContent>
            </Dialog>
        </main></AppShell></>;
}
