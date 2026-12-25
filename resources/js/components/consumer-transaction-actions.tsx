import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { router, useForm, usePage } from '@inertiajs/react';
import { Download, FileSpreadsheet, Plus } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Medic = { id: number; name: string; position: string };
type Package = { id: number; name: string; price: number; bandage_qty: number; ifaks_qty: number; painkiller_qty: number; category: string };
type Props = { unit: string; today: string; medics: Medic[]; packages: Package[]; canManual: boolean; canImport: boolean };
type ImportResult = { imported: number; errors: string[] };



export function ConsumerTransactionActions({ unit, today, medics, packages, canManual, canImport }: Props) {
    const [manualOpen, setManualOpen] = useState(false);
    const [importOpen, setImportOpen] = useState(false);
    const [manualMedic, setManualMedic] = useState('');
    const [importMedic, setImportMedic] = useState('');
    const [importResult, setImportResult] = useState<ImportResult | null>(null);
    const { status, manual_farmasi_token } = usePage<{ status?: string; manual_farmasi_token?: string | null }>().props;
    const manual = useForm({
        unit, transaction_date: today, consumer_name: '', medic_id: 0,
        package_mode: 'bundle', package_id: null as number | null,
        bandage_id: null as number | null, ifaks_id: null as number | null, painkiller_id: null as number | null,
    });
    const upload = useForm({ unit, medic_id: 0, excel_file: null as File | null });
    const selectedPackages = (manual.data.package_mode === 'bundle'
        ? [manual.data.package_id]
        : [manual.data.bandage_id, manual.data.ifaks_id, manual.data.painkiller_id])
        .flatMap(id => packages.filter(p => p.id === id));
    const totals = selectedPackages.reduce((sum, p) => ({
        price: sum.price + p.price, bandage: sum.bandage + p.bandage_qty,
        ifaks: sum.ifaks + p.ifaks_qty, painkiller: sum.painkiller + p.painkiller_qty,
    }), { price: 0, bandage: 0, ifaks: 0, painkiller: 0 });
    const medicLabel = (medic: Medic) => {
        const label = medic.name + ' · ' + medic.position;
        return medics.some(other => other.id !== medic.id && other.name === medic.name && other.position === medic.position)
            ? label + ' · #' + medic.id : label;
    };
    const packageSelect = (label: string, field: 'package_id' | 'bandage_id' | 'ifaks_id' | 'painkiller_id', filter: (p: Package) => boolean) =>
        <label className="grid gap-1.5 text-sm font-medium">{label}
            <Select value={String(manual.data[field] ?? '')} onValueChange={value => manual.setData(field, value ? Number(value) : null)}>
                <SelectTrigger aria-label={label} className="w-full min-w-0"><SelectValue /></SelectTrigger>
                <SelectContent>
                    <SelectItem value="">Pilih paket</SelectItem>
                    {packages.filter(filter).map(p => <SelectItem key={p.id} value={String(p.id)}>{p.name} (${p.price.toLocaleString('en-US')})</SelectItem>)}
                </SelectContent>
            </Select>
        </label>;
    const medicPicker = (value: string, change: (value: string) => void, setId: (id: number) => void, id: string) =>
        <label className="grid gap-1.5 text-sm font-medium">Nama medis
            <Input required list={id} value={value} placeholder="Ketik nama medis..." autoComplete="off" onChange={e => {
                change(e.target.value);
                setId(medics.find(m => medicLabel(m) === e.target.value)?.id ?? 0);
            }} />
            <datalist id={id}>{medics.map(m => <option key={m.id} value={medicLabel(m)} />)}</datalist>
        </label>;
    return <>
        <div className="flex flex-wrap gap-2">
            {canManual && <Dialog open={manualOpen} onOpenChange={setManualOpen}>
                <DialogTrigger render={<Button variant="outline" />}><Plus /> Input Manual</DialogTrigger>
                <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
                    <DialogHeader><DialogTitle>Input Rekap Farmasi Manual</DialogTitle><DialogDescription>Catat transaksi pada tanggal yang dipilih.</DialogDescription></DialogHeader>
                    <form className="grid gap-4" onSubmit={e => {
                        e.preventDefault();
                        if (manual.processing || !manual.data.medic_id || !manual_farmasi_token) return;
                        if (!selectedPackages.length) {
                            manual.setError('package_id', 'Pilih minimal satu paket farmasi.');
                            return;
                        }
                        manual.clearErrors('package_id');
                        manual.transform(data => ({ ...data, manual_farmasi_token }));
                        manual.post('/dashboard/consumers/manual' + window.location.search, { onSuccess: () => {
                            setManualOpen(false); setManualMedic(''); manual.reset();
                        } });
                    }}>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <label className="grid gap-1.5 text-sm font-medium">Tanggal transaksi
                                <Input required type="date" value={manual.data.transaction_date} onChange={e => manual.setData('transaction_date', e.target.value)} />
                            </label>
                            <label className="grid gap-1.5 text-sm font-medium">Citizen ID konsumen
                                <Input required pattern="(?=.*[A-Z])[A-Z0-9]{6,20}" title="Citizen ID harus 6–20 karakter dan mengandung huruf" placeholder="Contoh RH39IQLC" value={manual.data.consumer_name} onChange={e => manual.setData('consumer_name', e.target.value.toUpperCase().replace(/[^A-Z0-9]/g,''))} />
                            </label>
                        </div>
                        {medicPicker(manualMedic, setManualMedic, id => manual.setData('medic_id', id), 'manual-consumer-medics')}
                        <label className="grid gap-1.5 text-sm font-medium">Jenis paket
                            <Select value={manual.data.package_mode} onValueChange={value => { if (value && value!==manual.data.package_mode) {
                                manual.clearErrors('package_id');
                                manual.setData({...manual.data,package_mode:value,package_id:null,bandage_id:null,ifaks_id:null,painkiller_id:null});
                            } }}>
                                <SelectTrigger aria-label="Jenis paket" className="w-full"><SelectValue /></SelectTrigger>
                                <SelectContent><SelectItem value="bundle">Paket Combo</SelectItem><SelectItem value="custom">Paket Custom</SelectItem></SelectContent>
                            </Select>
                        </label>
                        {manual.data.package_mode === 'bundle'
                                ? packageSelect('Pilihan paket', 'package_id', p => p.category === 'bundle')
                            : <div className="grid gap-3 sm:grid-cols-3">
                                {packageSelect('Bandage', 'bandage_id', p => p.category === 'bandage')}
                                {packageSelect('IFAKS', 'ifaks_id', p => p.category === 'ifaks')}
                                {packageSelect('Painkiller', 'painkiller_id', p => p.category === 'painkiller')}
                            </div>}
                        <div className="grid grid-cols-2 gap-3 rounded-xl border bg-muted/30 p-4 sm:grid-cols-4">
                            {[['Bandage', totals.bandage], ['IFAKS', totals.ifaks], ['Painkiller', totals.painkiller], ['Total', `$${totals.price.toLocaleString('en-US')}`]].map(([label, value]) =>
                                <div key={label} className="text-sm"><p className="text-muted-foreground">{label}</p><p className="font-semibold">{value}</p></div>)}
                        </div>
                        {!manual_farmasi_token && <p role="alert">Token transaksi belum tersedia.{' '}
                            <Button type="button" variant="outline" onClick={() => router.reload({ only: ['manual_farmasi_token'] })}>Muat ulang token</Button>
                        </p>}
                        {Object.values(manual.errors).map((error, i) => <p key={i} className="text-destructive text-sm">{error}</p>)}
                        <DialogFooter><Button type="submit" disabled={manual.processing || !manual.data.medic_id || !manual_farmasi_token}>Simpan</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>}
            {canImport && <Dialog open={importOpen} onOpenChange={open => {
                setImportOpen(open);
                if (!open) { setImportResult(null); upload.setData('excel_file', null); }
            }}>
                <DialogTrigger render={<Button variant="outline" />}><FileSpreadsheet /> Import Excel</DialogTrigger>
                <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
                    <DialogHeader><DialogTitle>Import Data Konsumen</DialogTitle><DialogDescription>Aktifkan lembar Data Import atau lembar berisi empat kolom impor sebelum menyimpan Excel.</DialogDescription></DialogHeader>
                    <a className="text-primary inline-flex items-center gap-2 text-sm underline" href={`/dashboard/consumers/import-template?unit=${unit}`}><Download className="size-4" /> Download template</a>
                    <form className="grid gap-4" onSubmit={e => {
                        e.preventDefault();
                        if (upload.processing || !upload.data.medic_id || !upload.data.excel_file) return;
                        const input = e.currentTarget.querySelector<HTMLInputElement>('input[type=file]');
                        setImportResult(null);
                        upload.post('/dashboard/consumers/import', { forceFormData: true, onSuccess: page => {
                            const result = page.flash.consumer_import as ImportResult | undefined;
                            if (result) setImportResult(result);
                            upload.setData('excel_file', null);
                            if (input) input.value = '';
                        } });
                    }}>
                        {medicPicker(importMedic, setImportMedic, id => upload.setData('medic_id', id), 'import-consumer-medics')}
                        <label className="grid gap-1.5 text-sm font-medium">File Excel (.xlsx / .xls)
                            <span className="text-muted-foreground text-xs">Maksimal 5 MB. Gunakan kolom sesuai template.</span>
                            <Input required type="file" disabled={upload.processing} accept=".xlsx,.xls" onChange={e => {
                                setImportResult(null);
                                upload.clearErrors('excel_file');
                                const file=e.target.files?.[0] ?? null;
                                if (file && (file.size>5*1024*1024 || !/\.xlsx?$/i.test(file.name))) {
                                    e.target.value='';
                                    upload.setData('excel_file',null);
                                    upload.setError('excel_file','Pilih berkas XLS atau XLSX maksimal 5 MB.');
                                    return;
                                }
                                upload.setData('excel_file',file);
                            }} />
                        </label>
                        {Object.values(upload.errors).map((error, i) => <p key={i} className="text-destructive text-sm">{error}</p>)}
                        {importResult && <div role="status" className="border-border bg-muted/40 space-y-2 rounded-lg border p-3 text-sm">
                            <p className="font-medium">Import selesai · {importResult.imported} berhasil, {importResult.errors.length} dilewati.</p>
                            {importResult.errors.length > 0 && <ul className="max-h-48 list-disc space-y-1 overflow-y-auto pl-5">
                                {importResult.errors.map((error, i) => <li key={i}>{error}</li>)}
                            </ul>}
                        </div>}
                        <DialogFooter><Button type="submit" disabled={upload.processing || !upload.data.medic_id || !upload.data.excel_file}>Import Data</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>}
        </div>
        {status && <p role="status" className="border-border bg-muted/40 rounded-lg border p-3 text-sm">{status}</p>}
    </>;
}
