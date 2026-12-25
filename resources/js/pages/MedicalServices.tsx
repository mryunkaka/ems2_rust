import { useSearchableTable } from '@/components/table-pagination';
import { ChoiceField, dateRanges } from '@/components/choice-field';
import { Checkbox } from '@/components/ui/checkbox';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

const options: Record<string, [string,string][]> = {
    Pingsan:[['RS','PP_RS'],['Paleto','PP_PALETO'],['Gunung/Laut','PP_GUNUNG'],['Zona Perang','PP_PERANG'],['UFC','PP_UFC']],
    Treatment:[['RS','TR_RS'],['Luar','TR_LUAR']], Surat:[['Kesehatan','SK_KES'],['Psikologi','SK_PSI']],
    Operasi:[['Besar','OP_BESAR'],['Kecil','OP_KECIL']], 'Rawat Inap':[['Reguler','RI_REG'],['VIP','RI_VIP']],
    Kematian:[['Pemakaman','PEMAKAMAN'],['Kremasi','KREMASI']], Plastik:[['Operasi Plastik','PLASTIK']],
};
const areas = [['Head','Gauze'],['Body','Gauze'],['Left Arm','Iodine'],['Right Arm','Iodine'],
    ['Left Leg','Syringe'],['Right Leg','Syringe'],['Left Foot','Syringe'],['Right Foot','Syringe']];
type Rate = { code:string; minimum:number; maximum:number };
type PricePreview = { base:number; medicine_rate:number; total:number };
type Medic = { id:number; name:string; position:string | null };
type Sale = { id:number; time:string; service:string; detail:string; patient:string | null; payment:string | null; total:number; cash:number | null; billing:number | null };
type Props = { rates:Rate[]; medics:Medic[]; sales:Sale[]; items:{name:string;count:number}[]; range:string; from:string; to:string; can_delete:boolean };
const money = (n:number) => '$'+n.toLocaleString('id-ID');

function TeamMember({index, choices, selected, onChange}:{
    index:number; choices:Medic[]; selected:number; onChange:(id:number)=>void;
}) {
    const label=(m:Medic)=>m.name+' · '+(m.position ?? 'Medis')+' #'+m.id;
    const [query,setQuery]=useState('');
    const current=choices.find(m=>m.id===selected);
    const listId='operation-team-'+index;
    return <label className="grid gap-1 text-sm">Nama Tim {index+1}
        <Input list={listId} autoComplete="off" placeholder="Cari nama medis" value={current ? label(current) : query}
            onChange={e=>{
                const value=e.target.value;
                const match=choices.find(m=>label(m)===value);
                setQuery(match?'':value);
                onChange(match?.id ?? 0);
                e.target.setCustomValidity(value && !match ? 'Pilih nama medis dari daftar.' : '');
            }} />
        <datalist id={listId}>{choices.map(m=><option key={m.id} value={label(m)} />)}</datalist>
    </label>;
}

const draftLifetime = 7 * 24 * 60 * 60 * 1000;
const initial = { service_type:'',service_detail:'',operasi_tingkat:'',patient_name:'',location:'',qty:1,
    payment_type:'cash',meds:[] as string[],is_gunshot:false,dpjp:0,team:[] as number[] };
export default function MedicalServices({ rates,medics,sales,items,range,from,to,can_delete }: Props) {
    const form = useForm(initial);
    const { current_account } = usePage<{ current_account?: { id:number } | null }>().props;
    const draftKey = current_account ? `medical-services-draft:${document.documentElement.dataset.hospital}:${current_account.id}` : null;
    const [draftReady, setDraftReady] = useState(false);
    const [draftNotice, setDraftNotice] = useState('');
    const draftCleared = useRef(false);
    const byService = useRef(new Map<string, typeof initial>());
    useEffect(() => { byService.current.clear(); }, [draftKey]);
    const deletion = useForm({ ids:[] as number[],reason:'' });
    const [selected,setSelected] = useState<number[]>([]);
    const [confirm,setConfirm] = useState(false);
    const [period,setPeriod] = useState(range);
    const [start,setStart] = useState(from);
    const [end,setEnd] = useState(to);
    const [search,setSearch] = useState('');
    const { status } = usePage<{status?:string}>().props;
    const recap=useSearchableTable(sales,{
        Waktu:s=>s.time,Layanan:s=>s.service,Detail:s=>s.detail,Pasien:s=>s.patient,Pembayaran:s=>s.payment,Total:s=>s.total,
    },'Cari layanan, pasien, waktu, atau pembayaran',s=>[money(s.total)],{key:'Waktu',descending:true});
    const pageIds=recap.rows.map(s=>s.id);
    const f = form.data;
    const treatment = ['Pingsan','Treatment'].includes(f.service_type);
    const operation = f.service_type === 'Operasi';
    const detailOptions = options[f.service_type] ?? [];
    const code = detailOptions.find(([d]) => d === f.service_detail)?.[1];
    const rate = rates.find(r => r.code === code);
    const [preview, setPreview] = useState<{ key:string; price:PricePreview } | null>(null);
    const [previewError, setPreviewError] = useState<string | null>(null);
    const previewKey = JSON.stringify({ service_type:f.service_type, service_detail:f.service_detail,
        operasi_tingkat:operation ? f.operasi_tingkat || null : null, qty:f.qty, meds:treatment ? f.meds : [],
        is_gunshot:treatment && f.is_gunshot });
    const price = preview?.key === previewKey ? preview.price : null;
    const total = price?.total ?? 0;
    const medicine = price?.medicine_rate ?? 0;
    const billing=Math.floor(total/2);
    const cash=total-billing;
    const doctorShare=Math.floor(cash/2);
    const teamPool=cash-doctorShare;
    const teamCount=Math.max(1,f.team.length);
    const [editingCount,setEditingCount]=useState<string|null>(null);
    const assigned=f.team.filter(Boolean).length;
    useEffect(() => {
        if (!draftKey) return;
        try {
            const saved = JSON.parse(localStorage.getItem(draftKey) ?? 'null') as
                { savedAt?:number; fields?:Record<string, unknown> } | null;
            if (saved && typeof saved.savedAt === 'number' && Date.now() - saved.savedAt >= 0 &&
                Date.now() - saved.savedAt < draftLifetime && saved.fields) {
                const fields = saved.fields;
                const kind = typeof fields.service_type === 'string' && fields.service_type in options ? fields.service_type : '';
                const detail = options[kind]?.some(([value]) => value === fields.service_detail) ? String(fields.service_detail) : '';
                const operation = kind === 'Operasi';
                const validMedic = (id:unknown): id is number => typeof id === 'number' && medics.some(m => m.id === id);
                form.setData({
                    ...initial, service_type:kind, service_detail:detail,
                    operasi_tingkat:operation && ['Ringan','Sedang','Berat'].includes(String(fields.operasi_tingkat)) ? String(fields.operasi_tingkat) : '',
                    patient_name:typeof fields.patient_name === 'string' ? fields.patient_name.slice(0,100) : '',
                    location:typeof fields.location === 'string' && /^\d{0,4}$/.test(fields.location) ? fields.location : '',
                    qty:typeof fields.qty === 'number' && Number.isInteger(fields.qty) && fields.qty >= 1 && fields.qty <= 365 ? fields.qty : 1,
                    payment_type:fields.payment_type === 'billing' ? 'billing' : 'cash',
                    meds:['Pingsan','Treatment'].includes(kind) && Array.isArray(fields.meds)
                        ? [...new Set(fields.meds.filter((area):area is string => typeof area === 'string' && areas.some(([name]) => name === area)))] : [],
                    is_gunshot:['Pingsan','Treatment'].includes(kind) && fields.is_gunshot === true,
                    dpjp:operation && validMedic(fields.dpjp) ? Number(fields.dpjp) : 0,
                    team:operation && Array.isArray(fields.team) ? fields.team.slice(0,20).map((id,index,team)=>
                        validMedic(id) && id!==fields.dpjp && team.indexOf(id)===index ? id : 0) : [],
                });
                if (kind) setDraftNotice('Rancangan layanan sebelumnya dipulihkan.');
            } else if (saved) localStorage.removeItem(draftKey);
        } catch { /* Browser storage may be unavailable. */ }
        setDraftReady(true);
        // Load once for the signed-in account.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [draftKey]);
    useEffect(() => {
        if (!draftKey || !draftReady || !form.data.service_type || draftCleared.current) return;
        const timer = window.setTimeout(() => {
            if (draftCleared.current || document.documentElement.dataset.signingOut) return;
            try { localStorage.setItem(draftKey, JSON.stringify({ savedAt:Date.now(), fields:form.data })); }
            catch { /* Browser storage may be unavailable. */ }
        }, 500);
        return () => window.clearTimeout(timer);
    }, [draftKey, draftReady, form.data]);
    function clearDraft() {
        draftCleared.current = true;
        try { if (draftKey) localStorage.removeItem(draftKey); } catch { /* Storage may be unavailable. */ }
        setDraftNotice('');
    }
    function resetForm() {
        setEditingCount(null);
        byService.current.clear();
        clearDraft();
        form.reset();
        form.clearErrors();
        setSearch('');
    }
    useEffect(() => {
        if (!code || (operation && !f.operasi_tingkat)) return;
        const controller = new AbortController();
        const timer = window.setTimeout(() => {
            const csrf = document.cookie.split('; ').find(cookie => cookie.startsWith('XSRF-TOKEN='))?.slice('XSRF-TOKEN='.length);
            fetch('/dashboard/medical-services/preview', {
                method:'POST', credentials:'same-origin', signal:controller.signal,
                headers:{ 'Content-Type':'application/json', Accept:'application/json', 'X-Requested-With':'XMLHttpRequest',
                    ...(csrf ? { 'X-XSRF-TOKEN':decodeURIComponent(csrf) } : {}) },
                body:previewKey,
            }).then(async response => {
                if (response.ok) {
                    setPreviewError(null);
                    setPreview({ key:previewKey, price:await response.json() as PricePreview });
                } else setPreviewError(previewKey);
            }).catch(() => { if (!controller.signal.aborted) setPreviewError(previewKey); });
        }, 200);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [code, operation, f.operasi_tingkat, previewKey]);
    const needsLocation = f.service_type === 'Kematian' || (treatment && f.service_detail !== 'RS');
    const patient = !!f.service_type && !treatment;
    const doctors = medics.filter(m => ['co_asst','general_practitioner','specialist'].includes(m.position ?? ''));

    function typeChange(type:string) {
        setEditingCount(null);
        draftCleared.current = false;
        if (f.service_type) byService.current.set(f.service_type, f);
        const previous = byService.current.get(type);
        form.setData(previous ?? { ...initial, service_type:type, service_detail:type === 'Plastik' ? 'Operasi Plastik' : '' });
        setSearch('');
        setDraftNotice(previous ? 'Isian ' + type + ' dipulihkan.' : '');
        form.clearErrors();
    }
    function toggleMed(area:string) { form.setData('meds',f.meds.includes(area) ? f.meds.filter(a => a !== area) : [...f.meds,area]); }
    function submit(e:React.FormEvent) {
        e.preventDefault();
        if (form.processing || !f.service_type || !f.service_detail) return;
        if (operation && (!f.operasi_tingkat || !doctors.some(doctor => doctor.id === f.dpjp))) {
            form.setError('dpjp', 'Pilih tingkat operasi dan DPJP yang tersedia.');
            return;
        }
        form.transform(d => ({ ...d, operasi_tingkat:d.service_type === 'Operasi' ? d.operasi_tingkat : null,
            dpjp:d.service_type === 'Operasi' ? d.dpjp : null, team:d.service_type === 'Operasi' ? d.team.filter(id => id>0 && id !== d.dpjp) : [],
            location:needsLocation ? d.location : null }));
        form.post('/dashboard/medical-services',{onSuccess:resetForm});
    }
    return <><Head title="Medical Services" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Medical Services</h1><p className="text-muted-foreground text-sm">Input layanan sesuai regulasi rumah sakit.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        {draftNotice && <p role="status" className="text-muted-foreground text-sm">{draftNotice}</p>}
        <Card><CardContent><form className="space-y-4" onSubmit={submit}><h2 className="font-semibold">Input Layanan</h2>
            <div className="grid gap-3 md:grid-cols-2">
                <label className="grid gap-1 text-sm">Jenis Layanan<ChoiceField required label="Jenis Layanan" placeholder="Pilih layanan" value={f.service_type}
                    options={Object.keys(options).map(value => ({value,label:value}))} onChange={typeChange} /></label>
                {f.service_type && f.service_type !== 'Plastik' && <label className="grid gap-1 text-sm">Detail Layanan
                    <ChoiceField required label="Detail Layanan" placeholder="Pilih detail" value={f.service_detail}
                        options={detailOptions.map(([value]) => ({value,label:value}))} onChange={value => form.setData('service_detail',value)} /></label>}
                {operation && <label className="grid gap-1 text-sm">Tingkat Operasi<ChoiceField required label="Tingkat Operasi" placeholder="Pilih tingkat" value={f.operasi_tingkat}
                    options={['Ringan','Sedang','Berat'].map(value => ({value,label:value}))} onChange={value => form.setData('operasi_tingkat',value)} /></label>}
                {patient && <label className="grid gap-1 text-sm">Nama Pasien<Input maxLength={100} value={f.patient_name} onChange={e => form.setData('patient_name',e.target.value)} /></label>}
                {needsLocation && <label className="grid gap-1 text-sm">Koordinat Lokasi<Input inputMode="numeric" pattern="[0-9]{1,4}" maxLength={4}
                    value={f.location} onChange={e => form.setData('location',e.target.value.replace(/\D/g,'').slice(0,4))} /></label>}
                {f.service_type === 'Rawat Inap' && <label className="grid gap-1 text-sm">Jumlah / Hari<Input type="number" min={1} max={365} required
                    value={f.qty} onChange={e => form.setData('qty',Number(e.target.value))} /></label>}
                {f.service_type === 'Kematian' && <label className="grid gap-1 text-sm">Jenis Pembayaran<ChoiceField label="Jenis Pembayaran" value={f.payment_type}
                    options={[{value:'cash',label:'Cash'},{value:'billing',label:'Billing'}]} onChange={value => form.setData('payment_type',value)} /></label>}
            </div>
            {treatment && f.service_detail && <div className="border-border space-y-3 rounded-xl border p-3"><h3 className="font-medium">Kondisi Luka dan Obat</h3>
                <label className="flex items-center gap-2 text-sm"><Checkbox  checked={f.is_gunshot} onCheckedChange={e => form.setData('is_gunshot',e)} />Luka tembak / peluru</label>
                <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">{areas.map(([a,m]) => <label key={a} className="flex items-center gap-2 text-sm">
                    <Checkbox  checked={f.meds.includes(a)} onCheckedChange={() => toggleMed(a)} />{a} ({m})</label>)}</div>
                <p className="text-muted-foreground text-sm">{f.meds.length} item × {money(medicine)}</p></div>}
            {operation && <div className="border-border space-y-3 rounded-xl border p-3"><h3 className="font-medium">DPJP dan Tim</h3>
                <Input aria-label="Cari DPJP" placeholder="Cari DPJP" value={search} onChange={e => setSearch(e.target.value)} />
                <label className="grid gap-1 text-sm">DPJP<ChoiceField required label="DPJP" placeholder="Pilih dokter" value={f.dpjp ? String(f.dpjp) : ''}
                    options={doctors.filter(m => !search || m.name.toLowerCase().includes(search.toLowerCase()) || m.id === f.dpjp)
                        .map(m => ({value:String(m.id),label:m.name}))}
                    onChange={value => {
                        form.clearErrors('dpjp');
                        form.setData(current => ({...current, dpjp:Number(value), team:current.team.map(id=>id===Number(value)?0:id)}));
                    }} /></label>
                <label className="grid gap-1 text-sm">Jumlah Tim (tanpa dokter)
                    <Input type="number" min={1} max={20} required value={editingCount ?? teamCount} onBlur={()=>setEditingCount(null)} onChange={e=>{
                        setEditingCount(e.target.value);
                        const count=Number(e.target.value);
                        if (!Number.isInteger(count) || count<1 || count>20) return;
                        form.setData('team',Array.from({length:count},(_,i)=>f.team[i] ?? 0));
                    }} />
                </label>
                <div className="grid gap-3 sm:grid-cols-2">{Array.from({length:teamCount},(_,index)=>
                    <TeamMember key={index} index={index} selected={f.team[index] ?? 0}
                        choices={medics.filter(m=>m.id!==f.dpjp && (m.id===f.team[index] || !f.team.includes(m.id)))}
                        onChange={id=>form.setData('team',Array.from({length:teamCount},(_,i)=>i===index?id:f.team[i] ?? 0))} />
                )}</div>
                <p className="text-muted-foreground text-sm">{assigned} anggota dipilih. Pembagian saat disimpan mengikuti jumlah nama yang dipilih.</p>
                <dl className="grid grid-cols-2 gap-3 text-sm sm:grid-cols-3">
                    {Object.entries({Billing:billing,Cash:cash,DPJP:doctorShare,'Total tim':teamPool,
                        'Per anggota':assigned ? Math.floor(teamPool/assigned) : 0}).map(([label,value])=>
                        <div key={label}><dt className="text-muted-foreground">{label}</dt><dd className="font-medium">{money(value)}</dd></div>)}
                </dl>
            </div>}
            <div className="border-border rounded-xl border p-4"><p className="text-muted-foreground text-sm">Total Biaya</p>
                <p className="text-2xl font-semibold">{previewError === previewKey ? 'Pratinjau tarif tidak tersedia' : code && !price && (!operation || f.operasi_tingkat) ? 'Memuat pratinjau…' : money(total)}</p>
                {price && treatment && <p className="text-sm">Tarif dasar {money(price.base)} · Obat {f.meds.length} × {money(medicine)} = {money(f.meds.length*medicine)}</p>}
                {price && f.service_type==='Rawat Inap' && <p className="text-sm">{f.qty} hari × {money(price.base)} per hari</p>}
                {price && f.service_type==='Plastik' && <p className="text-sm">Cash {money(billing)} · Billing {money(cash)}</p>}
                {price && !operation && !['Kematian','Plastik'].includes(f.service_type) && <p className="text-sm">Pembayaran {f.service_type==='Rawat Inap'?'billing':'cash'}</p>}
                {rate && rate.maximum > rate.minimum && <p className="text-muted-foreground text-sm">Tarif rentang {money(rate.minimum)}–{money(rate.maximum)}. Nilai akhir dihitung saat disimpan.</p>}</div>
            {Object.values(form.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{String(e)}</p>)}
            <div className="flex flex-wrap gap-2"><Button type="submit" disabled={form.processing || !f.service_type || !f.service_detail}>Simpan</Button>
                <Button type="button" variant="outline" onClick={resetForm}>Bersihkan</Button></div>
        </form></CardContent></Card>
        <Card><CardContent><form className="flex flex-wrap items-end gap-3" onSubmit={e => { e.preventDefault(); router.get('/dashboard/medical-services',
            period === 'custom' ? {range:period,from:start,to:end} : {range:period}); }}>
            <label className="grid gap-1 text-sm">Rentang Tanggal<ChoiceField label="Rentang Tanggal" value={period} options={dateRanges} onChange={setPeriod} /></label>
            {period === 'custom' && <><label className="grid gap-1 text-sm">Dari<Input type="date" required value={start} onChange={e => setStart(e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Sampai<Input type="date" required min={start} value={end} onChange={e => setEnd(e.target.value)} /></label></>}
            <Button type="submit">Terapkan Filter</Button></form><p className="text-muted-foreground mt-2 text-sm">{from} – {to}</p></CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Rekap Pemakaian dan Keuangan</h2>
            <div className="grid gap-4 sm:grid-cols-2"><div><h3 className="font-medium">Item Medis Digunakan</h3>
                {['Bandage','P3K','Gauze','Iodine','Syringe'].map(name => <p className="text-sm" key={name}>{name}: {items.find(i => i.name === name)?.count ?? 0}</p>)}</div>
                <div><h3 className="font-medium">Ringkasan Keuangan</h3><p className="text-sm">Billing: {money(sales.reduce((n,s) => n+(s.billing ?? 0),0))}</p>
                    <p className="text-sm">Cash: {money(sales.reduce((n,s) => n+(s.cash ?? 0),0))}</p>
                    <p className="font-medium">Total: {money(sales.reduce((n,s) => n+s.total,0))}</p></div></div>
        </CardContent></Card>
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Rekap Transaksi EMS</h2>{recap.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader className="text-muted-foreground"><TableRow>
                {can_delete && <TableHead className="p-2"><Checkbox aria-label="Pilih semua pada halaman ini" checked={!!pageIds.length && pageIds.every(id=>selected.includes(id))}
                    onCheckedChange={e=>setSelected(old=>e ? [...new Set([...old,...pageIds])] : old.filter(id=>!pageIds.includes(id)))} /></TableHead>}
                {['Waktu','Layanan','Detail','Pasien','Pembayaran','Total'].map(recap.heading)}
            </TableRow></TableHeader><TableBody>{recap.rows.map(s => <TableRow key={s.id} className="border-border border-t">
                {can_delete && <TableCell className="p-2"><Checkbox  aria-label={'Pilih transaksi '+s.id} checked={selected.includes(s.id)}
                    onCheckedChange={() => setSelected(a => a.includes(s.id) ? a.filter(id => id !== s.id) : [...a,s.id])} /></TableCell>}
                {[s.time,s.service,s.detail,s.patient ?? '—',s.payment ?? '—',money(s.total)].map((v,i) => <TableCell className="whitespace-nowrap p-2" key={i}>{v}</TableCell>)}
            </TableRow>)}</TableBody></Table></div>
            {!recap.total ? <p className="text-muted-foreground">Tidak ada transaksi yang sesuai.</p> :
                <p className="text-right font-semibold">Total halaman ini {money(recap.rows.reduce((sum,s)=>sum+s.total,0))}</p>}
            {can_delete && selected.length>0 && <div className="flex flex-wrap items-center gap-2 text-sm">
                <span>{selected.length} transaksi dipilih di semua halaman · maksimal 100</span>
                <Button variant="outline" onClick={()=>setSelected([])}>Batalkan pilihan</Button>
            </div>}
            {can_delete && <Button variant="destructive" disabled={!selected.length || selected.length > 100} onClick={() => { deletion.setData({ids:selected,reason:''}); deletion.clearErrors(); setConfirm(true); }}>Hapus Terpilih</Button>}
        </CardContent></Card>
        <Dialog open={confirm} onOpenChange={setConfirm}><DialogContent><DialogHeader><DialogTitle>Hapus Transaksi</DialogTitle>
            <DialogDescription>{selected.length} transaksi akan dihapus dan dicatat dalam audit.</DialogDescription></DialogHeader>
            <ul className="max-h-40 overflow-auto text-sm">{sales.filter(s=>selected.includes(s.id)).map(s=>
                <li key={s.id}>{s.time} · {s.service} · {s.patient ?? '—'} · {money(s.total)}</li>)}</ul>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); deletion.post('/dashboard/medical-services/delete',{onSuccess:() => {setConfirm(false);setSelected([]);}}); }}>
                <label className="grid gap-1 text-sm">Alasan<Textarea required minLength={5} maxLength={500} value={deletion.data.reason} onChange={e => deletion.setData('reason',e.target.value)} /></label>
                {Object.values(deletion.errors).map((e,i) => <p className="text-destructive" key={i}>{String(e)}</p>)}
                <DialogFooter><Button type="submit" variant="destructive" disabled={deletion.processing}>Hapus</Button></DialogFooter>
            </form></DialogContent></Dialog>
    </main></AppShell></>;
}
