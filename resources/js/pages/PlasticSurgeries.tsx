import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Autocomplete, AutocompleteContent, AutocompleteEmpty, AutocompleteInput, AutocompleteItem, AutocompleteList } from '@/components/reui/autocomplete';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Medic = {id:number; name:string; position:string | null};
type Surgery = {id:number; date:string; medic:string; kind:string; supervisor:string; reason:string | null;
    status:string; approved_by:string | null; approved_at:string | null; can_review:boolean; can_view_reason:boolean};
type Props = {medics:Medic[]; rows:Surgery[]; name:string; remaining_days:number};
const today = () => new Date(Date.now()+7*3600000).toISOString().slice(0,10);
const types = ['Rekonstruksi Wajah','Suntik Putih'];
const dateFormatter = new Intl.DateTimeFormat('id-ID',{day:'numeric',month:'long',year:'numeric',timeZone:'Asia/Jakarta'});
const formatDate = (value:string) => {
    const date = new Date(value.length === 10 ? value+'T12:00:00+07:00' : value.replace(' ','T')+'+07:00');
    return Number.isNaN(date.getTime()) ? value : dateFormatter.format(date);
};

export default function PlasticSurgeries({medics,rows,name,remaining_days}:Props) {
    const form = useForm({tanggal:today(),jenis_operasi:'',id_penanggung_jawab:0,alasan:''});
    const [medicSearch,setMedicSearch] = useState('');
    const [reviewing,setReviewing]=useState(false);
    const [reviewError,setReviewError]=useState('');
    const history=useSearchableTable(rows,{
        Tanggal:r=>r.date,'Nama Medis':r=>r.medic,'Jenis Operasi':r=>r.kind,'Yang Menangani':r=>r.supervisor,
        Status:r=>r.status,'Approved By':r=>r.approved_by,
    },'Cari nama medis, tanggal, jenis operasi, atau status',r=>[formatDate(r.date),r.approved_at && formatDate(r.approved_at)],{key:'Tanggal',descending:true});
    const {url,props:{status}} = usePage<{status?:string}>();
    const [selected,setSelected] = useState<Surgery | null>(() => {
        const id = new URL(url, 'http://localhost').searchParams.get('review');
        return rows.find(r => String(r.id) === id && r.can_review) ?? null;
    });
    const [pickerOpen,setPickerOpen] = useState(false);
    const choices = medics.filter(m => m.name.toLowerCase().includes(medicSearch.trim().toLowerCase()));
    function selectMedic(medic:Medic) {
        setMedicSearch(medic.name);
        form.setData('id_penanggung_jawab',medic.id);
        setPickerOpen(false);
    }
    function review(value:string) {
        if (reviewing || !selected?.can_review) return;
        if (selected && confirm(value === 'approved' ? 'Setujui pengajuan ini?' : 'Tolak pengajuan ini?')) {
            setReviewing(true);
            setReviewError('');
            router.post('/dashboard/plastic-surgeries/'+selected.id+'/review',{status:value},{
                onSuccess:()=>setSelected(null),onFinish:()=>setReviewing(false),
                onError:errors=>setReviewError(Object.values(errors).join(' ')),
            });
        }
    }
    return <><Head title="Plastic Surgery" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Plastic Surgery</h1>
            <p className="text-muted-foreground text-sm">Pengajuan dan riwayat operasi plastik medis.</p></header>
        {status && <p role="status" className="text-emerald-700">{status}</p>}
        <Card><CardContent><div className="mb-4 flex flex-wrap items-center justify-between gap-2"><h2 className="text-lg font-semibold">Input Operasi Plastik</h2>
            <Badge className={remaining_days > 0 ? 'bg-red-100 text-red-800' : 'bg-emerald-100 text-emerald-800'}>{remaining_days > 0 ? `${remaining_days} hari lagi` : 'Sudah bisa'}</Badge></div>
            <form className="grid gap-4 sm:grid-cols-2" onSubmit={e => {e.preventDefault();if (remaining_days || form.processing || !form.data.alasan.trim() || !form.data.id_penanggung_jawab) return;form.post('/dashboard/plastic-surgeries',{
                onSuccess:() => {form.reset();setMedicSearch('');}});}}>
                <label className="grid gap-1 text-sm">Nama Medis<Input value={name} readOnly /></label>
                <label className="grid gap-1 text-sm">Tanggal<Input type="date" required value={form.data.tanggal} onChange={e => form.setData('tanggal',e.target.value)} /></label>
                <label className="grid gap-1 text-sm">Jenis Operasi Plastik<FormSelect required className={nativeSelectClass()}
                    value={form.data.jenis_operasi} onValueChange={selectedValue => form.setData('jenis_operasi',selectedValue)}>
                    <option value="">Pilih jenis operasi</option>{types.map(t => <option key={t}>{t}</option>)}</FormSelect></label>
                <div className="grid gap-1 text-sm"><label htmlFor="medic-search">Yang Menangani</label>
                    <Autocomplete items={choices} value={medicSearch} open={pickerOpen} onOpenChange={setPickerOpen}
                        itemToStringValue={m => m.name} filter={null}
                        onValueChange={(value, details) => {
                            setMedicSearch(value);
                            if (details.reason === 'input-change') { form.setData('id_penanggung_jawab',0); setPickerOpen(true); }
                            if (details.reason === 'item-press') {
                                const medic = choices.find(m => m.name === value);
                                if (medic) selectMedic(medic);
                            }
                        }}>
                        <div className="relative"><AutocompleteInput id="medic-search" placeholder="Cari nama medis..." autoComplete="off"
                            onFocus={() => setPickerOpen(true)} />
                            <AutocompleteContent><AutocompleteEmpty>Tidak ada nama yang cocok.</AutocompleteEmpty>
                                <AutocompleteList>{choices.map(m => <AutocompleteItem key={m.id} value={m} onClick={() => selectMedic(m)}>
                                    <span>{m.name} · {m.position === 'co_asst' ? 'Co. Asst' : m.position === 'general_practitioner' ? 'Dokter Umum' : 'Dokter Spesialis'}</span>
                                </AutocompleteItem>)}</AutocompleteList></AutocompleteContent>
                        </div>
                    </Autocomplete>
                    <p className="text-muted-foreground">Minimal Co. Asst.</p></div>
                <label className="grid gap-1 text-sm sm:col-span-2">Alasan<Textarea required rows={4} maxLength={3000} value={form.data.alasan}
                    onChange={e => form.setData('alasan',e.target.value)} /></label>
                {Object.values(form.errors).map((e,i) => <p role="alert" className="text-destructive text-sm" key={i}>{String(e)}</p>)}
                <div className="sm:col-span-2"><Button type="submit" disabled={form.processing || !form.data.alasan.trim() || remaining_days > 0 || !form.data.id_penanggung_jawab}>Simpan Data Operasi</Button>
                    {remaining_days > 0 && <p role="status" className="text-destructive mt-2 text-sm">Tunggu {remaining_days} hari lagi untuk pengajuan operasi plastik berikutnya.</p>}</div>
            </form></CardContent></Card>
        <Card><CardContent><h2 className="mb-3 text-lg font-semibold">Riwayat Operasi Plastik</h2>
            {history.controls}
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow>
                {['#','Tanggal','Nama Medis','Jenis Operasi','Yang Menangani','Status','Approved By','Aksi'].map(history.heading)}</TableRow></TableHeader><TableBody>
                {history.rows.map((r,i) => <TableRow className="border-border border-b" key={r.id}>
                    <TableCell className="p-2">{history.offset+i+1}</TableCell><TableCell className="whitespace-nowrap p-2">{formatDate(r.date)}</TableCell><TableCell className="p-2">{r.medic}</TableCell>
                    <TableCell className="p-2">{r.kind}</TableCell><TableCell className="p-2">{r.supervisor}</TableCell>
                    <TableCell className="p-2"><Badge className={r.status === 'approved' ? 'bg-emerald-100 text-emerald-800' : r.status === 'rejected' ? 'bg-red-100 text-red-800' : 'bg-amber-100 text-amber-900'}>{r.status}</Badge></TableCell>
                    <TableCell className="p-2">{r.approved_by ?? '—'}{r.approved_at && <p className="text-muted-foreground">{formatDate(r.approved_at)}</p>}</TableCell>
                    <TableCell className="p-2">{r.can_view_reason && <Button variant="outline" onClick={() => {setReviewError('');setSelected(r);}}>Lihat Alasan</Button>}</TableCell>
                </TableRow>)}</TableBody></Table></div>
            {!history.total && <p className="text-muted-foreground text-sm">Tidak ada riwayat yang sesuai.</p>}
        </CardContent></Card>
        <Dialog open={!!selected} onOpenChange={o => {if (!o && !reviewing) setSelected(null);}}><DialogContent>
            <DialogHeader><DialogTitle>Alasan Operasi</DialogTitle><DialogDescription>{selected && [selected.medic,selected.kind, formatDate(selected.date), 'Ditangani '+selected.supervisor].join(' · ')}</DialogDescription></DialogHeader>
            <p className="whitespace-pre-line text-sm">{selected?.reason}</p>
            {reviewError && <p role="alert" className="text-destructive text-sm">{reviewError}</p>}
            <DialogFooter>{selected?.can_review && <><Button variant="destructive" disabled={reviewing} onClick={() => review('rejected')}>Tolak</Button>
                <Button disabled={reviewing} onClick={() => review('approved')}>Setujui</Button></>}</DialogFooter>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
