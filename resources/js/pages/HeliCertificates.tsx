import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, useForm, usePage } from '@inertiajs/react';
import { CalendarClock, FileImage, Pencil, Plane, Settings2 } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type Certificate = {
    id: number; name: string; position: string | null; role: string | null; division: string | null;
    joined: string | null; valid_from: string | null; valid_until: string | null;
    active: boolean; valid: boolean; disabled: boolean; has_file: boolean; file_available: boolean;
};
type Settings = { starts_at: string; ends_at: string; max_slots: number; min_position: string | null };
type Props = { certificates: Certificate[]; settings: Settings | null; hospital: 'roxwood' | 'alta'; can_manage: boolean };
const positions: Record<string, string> = {
    trainee: 'Trainee', paramedic: 'Paramedic', co_asst: 'Co. Assistant',
    general_practitioner: 'General Practitioner', specialist: 'Specialist',
};
const emptyCertificate = { valid_from: '', valid_until: '', certificate: null as File | null, delete_certificate: false };

function licenseStatus(c: Certificate) {
    return c.disabled ? 'Nonaktif' : 'Aktif';
}
function periodLabel(c: Certificate) {
    return c.valid ? 'Berlaku' : 'Kedaluwarsa';
}
function PeriodBadge({ certificate }: { certificate: Certificate }) {
    return <Badge variant="outline" className={certificate.valid
        ? 'border-emerald-300 bg-emerald-50 text-emerald-800 dark:border-emerald-800 dark:bg-emerald-950 dark:text-emerald-200'
        : 'border-red-300 bg-red-50 text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200'}>
        {periodLabel(certificate)}
    </Badge>;
}
function dateLabel(value: string | null) {
    if (!value) return '—';
    const date = new Date(value + 'T12:00:00');
    return Number.isNaN(date.getTime()) ? '—' : date.toLocaleDateString('id-ID', { day: '2-digit', month: 'short', year: 'numeric' });
}
function dutyLabel(seconds: number) {
    const minutes = Math.floor(seconds / 60);
    return `${Math.floor(minutes / 60)} jam ${minutes % 60} mnt`;
}

export default function HeliCertificates({ certificates, settings, hospital, can_manage }: Props) {
    const [editing, setEditing] = useState<Certificate | null>(null);
    const [settingsOpen, setSettingsOpen] = useState(false);
    const [duty, setDuty] = useState<Record<string, number> | null>(null);
    const [failedIds, setFailedIds] = useState<Set<string> | null>(null);
    const [dutyState, setDutyState] = useState<'loading' | 'ready' | 'error'>('loading');
    const [retry, setRetry] = useState(0);
    useEffect(() => {
        const controller = new AbortController();
        setDutyState('loading');
        setDuty(null);
        setFailedIds(null);
        fetch('/dashboard/heli-certificates/duty?'+new URLSearchParams({unit: hospital}), {signal:controller.signal, credentials:'same-origin', cache:'no-store'})
            .then(response => { if (!response.ok) throw new Error('Duty unavailable'); return response.json(); })
            .then(data => {
                if (!data.success || !data.duty_hours) throw new Error('Duty unavailable');
                if (!controller.signal.aborted) { setDuty(data.duty_hours); setFailedIds(data.failed_ids ? new Set<string>(data.failed_ids.map(String)) : null); setDutyState(data.partial ? 'error' : 'ready'); }
            })
            .catch(() => { if (!controller.signal.aborted) setDutyState('error'); });
        return () => controller.abort();
    }, [hospital, retry]);
    const form = useForm({ ...emptyCertificate });
    const licenseForm = useForm({ license_action: '' });
    const settingsForm = useForm({ starts_at: '', ends_at: '', max_slots: 10, min_position: '' });
    const { status } = usePage<{ status?: string }>().props;
    const list=useSearchableTable(certificates,{
        Nama:c=>c.name,Jabatan:c=>positions[c.position ?? ''] ?? c.position,Role:c=>c.role,Division:c=>c.division,
        'Tanggal Masuk':c=>c.joined,'Masa Berlaku':c=>c.valid_until,'Jam Duty':c=>duty?.[c.id],
        'Status Sertifikat':licenseStatus,'Status User':c=>c.active?'Aktif':'Nonaktif',
        Sertifikat:c=>c.file_available?'Tersedia':'Tidak tersedia',
    },'Cari nama, jabatan, divisi, status, atau tanggal',c=>[periodLabel(c),c.valid_from,dateLabel(c.valid_from),dateLabel(c.valid_until),dateLabel(c.joined)],{key:'Nama',descending:false});
    const datesRequired=!!(form.data.certificate || form.data.valid_from || form.data.valid_until);
    const oversized=(form.data.certificate?.size ?? 0)>1024*1024;
    const currentPeriods = certificates.filter(c => c.valid).length;
    const disabledLicenses = certificates.filter(c => c.disabled).length;
    function exportLicenses() {
        const lines=(status:string)=>certificates.filter(c=>licenseStatus(c)===status).map((c,i)=>
            String(i+1).padStart(2,'0')+'. '+c.name+' - '+(positions[c.position ?? ''] ?? c.position ?? '—')+' · '+periodLabel(c)).join('\n') || 'Tidak ada';
        const text=['DAFTAR SERTIFIKAT HELI','','AKTIF',lines('Aktif'),'','NONAKTIF',lines('Nonaktif'),''].join('\n');
        const url=URL.createObjectURL(new Blob([text],{type:'text/plain;charset=utf-8'}));
        const link=document.createElement('a');
        const stamp=new Intl.DateTimeFormat('sv-SE',{timeZone:'Asia/Jakarta',dateStyle:'short',timeStyle:'medium'}).format(new Date()).replace(' ','_').replaceAll(':','-');
        link.download='daftar_sertifikat_heli_'+stamp+'.txt';
        link.href=url;
        link.click();
        setTimeout(()=>URL.revokeObjectURL(url),1000);
    }
    function edit(item: Certificate) {
        form.clearErrors();
        form.setData({ ...emptyCertificate, valid_from: item.valid_from ?? '', valid_until: item.valid_until ?? '' });
        setEditing(item);
    }
    function toggleLicense() {
        if (!editing || licenseForm.processing) return;
        const question = editing.disabled
            ? 'Aktifkan kembali sertifikat heli ' + editing.name + '? Tanggal berlaku tidak berubah.'
            : 'Nonaktifkan sertifikat heli ' + editing.name + '? Berkas dan tanggal berlaku tetap tersimpan.';
        if (!window.confirm(question)) return;
        licenseForm.transform(() => ({ license_action: editing.disabled ? 'enable' : 'disable' }));
        licenseForm.post(`/dashboard/heli-certificates/${editing.id}/update`, {
            preserveScroll: true,
            onSuccess: () => { setEditing(null); setRetry(n => n + 1); },
        });
    }
    function saveCertificate(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!editing || licenseForm.processing) return;
        form.post(`/dashboard/heli-certificates/${editing.id}/update`, {
            forceFormData: true, preserveScroll: true, onSuccess: () => { setEditing(null); setRetry(n => n + 1); },
        });
    }
    function openSettings() {
        settingsForm.clearErrors();
        settingsForm.setData({
            starts_at: settings?.starts_at ?? '', ends_at: settings?.ends_at ?? '',
            max_slots: settings?.max_slots ?? 10, min_position: settings?.min_position ?? '',
        });
        setSettingsOpen(true);
    }
    function saveSettings(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        settingsForm.post('/dashboard/heli-certificates/settings', {
            preserveScroll: true, onSuccess: () => setSettingsOpen(false),
        });
    }

    return <>
        <Head title="Heli Certificates" />
        <AppShell>
            <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                <header className="flex flex-wrap items-end justify-between gap-3">
                    <div className="space-y-1">
                        <p className="text-muted-foreground flex items-center gap-2 text-sm"><Plane className="size-4" /> {hospital === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'}</p>
                        <h1 className="text-2xl font-semibold tracking-tight">Heli Certificates</h1>
                        <p className="text-muted-foreground text-sm">Daftar sertifikat Heli dan masa berlaku tenaga medis.</p>
                    </div>
                    {can_manage && <Button onClick={openSettings}><Settings2 className="size-4" /> Registration Settings</Button>}
                </header>
                {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}
                <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6">
                    {Object.entries({'Pemilik sertifikat':certificates.length,'Pengguna aktif':certificates.filter(c=>c.active).length,
                        'Lisensi aktif':certificates.length-disabledLicenses,'Lisensi nonaktif':disabledLicenses,
                        'Berlaku':currentPeriods,'Kedaluwarsa':certificates.length-currentPeriods}).map(([label,value])=>
                        <Card key={label}><CardContent><p className="text-muted-foreground text-sm">{label}</p><p className="text-2xl font-semibold">{value}</p></CardContent></Card>)}
                </div>
                <p className="text-muted-foreground text-sm">
                    Sertifikat tetap aktif meski masa berlaku berakhir atau jam duty belum terpenuhi.
                    {can_manage && ' Gunakan Edit Heli Certificate untuk menonaktifkannya.'}
                </p>
                {settings && <Card><CardContent className="flex flex-wrap items-center gap-3">
                    <CalendarClock className="size-5 text-muted-foreground" />
                    <div className="text-sm"><p className="font-medium">Periode Pendaftaran</p>
                        <p className="text-muted-foreground">{settings.starts_at.replace('T', ' ')} – {settings.ends_at.replace('T', ' ')}</p></div>
                    <Badge variant="secondary">{settings.max_slots} slot</Badge>
                    <Badge variant="secondary">{settings.min_position ? positions[settings.min_position] ?? settings.min_position : 'Semua jabatan'}</Badge>
                </CardContent></Card>}
                <Card>
                    <div className="flex flex-wrap items-center justify-between gap-3 border-b px-4 pb-4 sm:px-6">
                        <h2 className="font-semibold">Certificate List</h2>
                        <div className="flex flex-wrap items-center gap-2">
                            <Button type="button" variant="outline" disabled={!certificates.length} onClick={exportLicenses}>Ekspor teks</Button>

                        </div>
                    </div>
                    <CardContent className="pt-4">
                        {dutyState === 'error' && <div className="mb-3 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                            {duty ? 'Sebagian periode jam duty gagal dimuat.' : 'Jam duty belum tersedia.'} <Button variant="outline" size="sm" onClick={() => setRetry(n => n+1)}>Muat ulang</Button>
                        </div>}
                        {list.controls}
                        <div className="min-w-0 rounded-xl border">
                            <Table className="w-full text-left text-sm">
                                <TableHeader className="bg-muted text-muted-foreground"><TableRow>
                                    {['#', 'Nama', 'Jabatan', 'Role', 'Division', 'Tanggal Masuk', 'Masa Berlaku', 'Jam Duty', 'Status Sertifikat', 'Status User', 'Sertifikat', 'Aksi'].map(list.heading)}
                                </TableRow></TableHeader>
                                <TableBody className="divide-y">
                                    {list.total === 0 ? <TableRow><TableCell colSpan={12} className="text-muted-foreground px-4 py-8 text-center">Tidak ada sertifikat ditemukan.</TableCell></TableRow> : list.rows.map((item, index) =>
                                        <TableRow key={item.id} className="hover:bg-muted/40">
                                            <TableCell className="px-4 py-3">{list.offset + index + 1}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3 font-medium">{item.name}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{positions[item.position ?? ''] ?? item.position ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.role ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.division ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{dateLabel(item.joined)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3"><div className="flex flex-col items-start gap-1">
                                                <PeriodBadge certificate={item} />
                                                <span>{dateLabel(item.valid_from)} – {dateLabel(item.valid_until)}</span>
                                            </div></TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.disabled ? '—' : !item.valid_from || !item.valid_until ? 'Tanggal belum lengkap'
                                                : item.valid_from > item.valid_until ? 'Periksa rentang tanggal'
                                                : dutyState === 'loading' ? 'Memuat…'
                                                : duty?.[item.id] !== undefined ? dutyLabel(duty[item.id])
                                                : dutyState === 'error' && (!failedIds || failedIds.has(String(item.id))) ? 'Gagal dimuat' : 'Belum ada data yang cocok'}</TableCell>
                                            <TableCell className="px-4 py-3">{can_manage ? <Button size="sm" variant="outline" onClick={()=>edit(item)}>{licenseStatus(item)}</Button> : <Badge variant={item.disabled ? 'outline' : 'secondary'}>{licenseStatus(item)}</Badge>}</TableCell>
                                            <TableCell className="px-4 py-3">{item.active ? 'Aktif' : 'Nonaktif'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-4 py-3">{item.file_available ?
                                                <a className="text-primary inline-flex items-center gap-1" href={`/dashboard/heli-certificates/${item.id}/file`} target="_blank" rel="noreferrer"><FileImage className="size-4" /> Lihat</a> :
                                                <span className="text-muted-foreground">{item.has_file ? 'Dokumen lama' : '—'}</span>}</TableCell>
                                            <TableCell className="px-4 py-3">{can_manage && <Button variant="outline" size="sm" onClick={() => edit(item)}><Pencil className="size-3.5" /> Edit</Button>}</TableCell>
                                        </TableRow>)}
                                </TableBody>
                            </Table>
                        </div>
                    </CardContent>
                </Card>
            </main>
            <Dialog open={!!editing} onOpenChange={(open) => { if (!open) setEditing(null); }}>
                <DialogContent className="max-h-[90dvh] overflow-y-auto">
                    <DialogHeader><DialogTitle>Edit Heli Certificate</DialogTitle><DialogDescription>{editing?.name}</DialogDescription></DialogHeader>
                    {editing && <div className="flex items-center gap-2 text-sm">
                        <PeriodBadge certificate={editing} />
                        <span>Status sertifikat {licenseStatus(editing).toLowerCase()}</span>
                    </div>}
                    <form className="space-y-4" onSubmit={saveCertificate}>
                        {editing?.file_available && <a className="text-primary underline" target="_blank" rel="noreferrer" href={`/dashboard/heli-certificates/${editing.id}/file`}>Buka sertifikat saat ini</a>}
                        {(['valid_from', 'valid_until'] as const).map((key) => <label key={key} className="grid gap-1.5 text-sm font-medium">
                            {key === 'valid_from' ? 'Mulai Berlaku' : 'Akhir Berlaku'}
                            <Input type="date" required={datesRequired} min={key==='valid_until'?form.data.valid_from:undefined} value={form.data[key]} onChange={(e) => form.setData(key, e.target.value)} />
                            {form.errors[key] && <span className="text-destructive">{form.errors[key]}</span>}
                        </label>)}
                        <label className="grid gap-1.5 text-sm font-medium">Unggah Sertifikat
                            <Input type="file" disabled={form.data.delete_certificate} accept="image/jpeg,image/png" onChange={(e) => form.setData('certificate', e.target.files?.[0] ?? null)} />
                            <span className="text-xs text-muted-foreground">JPG atau PNG, maksimal 1 MB. Isi kedua tanggal saat mengunggah berkas baru.</span>
                            {oversized && <span role="alert" className="text-destructive">Berkas melebihi 1 MB.</span>}
                            {form.errors.certificate && <span className="text-destructive">{form.errors.certificate}</span>}
                        </label>
                        <label className="flex items-center gap-2 text-sm"><Checkbox disabled={!!form.data.certificate || !editing?.has_file} checked={form.data.delete_certificate}
                            onCheckedChange={(e) => form.setData('delete_certificate', e)} /> Hapus sertifikat</label>
                        <DialogFooter className="flex-wrap">
                            {editing?.has_file && (
                                <Button type="button" variant="outline"
                                    className={editing.disabled ? 'sm:mr-auto' : 'text-destructive sm:mr-auto'}
                                    disabled={form.processing || licenseForm.processing || form.data.delete_certificate ||
                                        !!form.data.certificate || form.data.valid_from !== (editing.valid_from ?? '') ||
                                        form.data.valid_until !== (editing.valid_until ?? '')}
                                    onClick={toggleLicense}>
                                    {editing.disabled ? 'Aktifkan kembali' : 'Nonaktifkan sertifikat'}
                                </Button>
                            )}
                            <Button type="button" variant="outline" onClick={() => setEditing(null)}>Batal</Button>
                            <Button type="submit" disabled={form.processing || licenseForm.processing || oversized}>Simpan</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
            <Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
                <DialogContent className="max-h-[90dvh] overflow-y-auto">
                    <DialogHeader><DialogTitle>Registration Settings</DialogTitle><DialogDescription>Atur periode dan persyaratan pendaftaran Heli.</DialogDescription></DialogHeader>
                    <form className="space-y-4" onSubmit={saveSettings}>
                        {(['starts_at', 'ends_at'] as const).map((key) => <label key={key} className="grid gap-1.5 text-sm font-medium">
                            {key === 'starts_at' ? 'Waktu Mulai' : 'Waktu Selesai'}
                            <Input type="datetime-local" required min={key==='ends_at'?settingsForm.data.starts_at:undefined} value={settingsForm.data[key]} onChange={(e) => settingsForm.setData(key, e.target.value)} />
                            {settingsForm.errors[key] && <span className="text-destructive">{settingsForm.errors[key]}</span>}
                        </label>)}
                        <label className="grid gap-1.5 text-sm font-medium">Jumlah Slot
                            <Input type="number" min={1} max={100} required value={settingsForm.data.max_slots} onChange={(e) => settingsForm.setData('max_slots', Number(e.target.value))} />
                            {settingsForm.errors.max_slots && <span className="text-destructive">{settingsForm.errors.max_slots}</span>}
                        </label>
                        <label className="grid gap-1.5 text-sm font-medium">Jabatan Minimal
                            <FormSelect className={nativeSelectClass()} value={settingsForm.data.min_position} onValueChange={selectedValue => settingsForm.setData('min_position', selectedValue)}>
                                <option value="">Semua jabatan</option>{Object.entries(positions).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
                            </FormSelect>
                        </label>
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setSettingsOpen(false)}>Batal</Button>
                            <Button type="submit" disabled={settingsForm.processing}>Simpan</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </AppShell>
    </>;
}
