import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { BadgeCheck, CalendarClock, Camera, ClipboardList, Search, ShieldPlus, Trash2 } from 'lucide-react';
import { useRef, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type PartnershipRecord = {
    id: number;
    service_at: string;
    action_type: string;
    police_badge_no: string;
    badge_file_url: string | null;
    badge_file_legacy: boolean;
    input_by_name: string;
    can_delete: boolean;
};

type Props = {
    recent: PartnershipRecord[];
    unit_code: string;
    recap: PartnershipRecord[];
    range: string;
    from: string;
    to: string;
    period_start: string;
    period_end: string;
    default_service_at: string;
    status?: string;
};

type PartnershipForm = {
    badge_file: File | null;
    action_type: string;
    service_at: string;
};

export default function PolicePartnerships({
    unit_code,
    recent,
    recap,
    range,
    from,
    to,
    period_start,
    period_end,
    default_service_at,
}: Props) {
    const columns = {
        'Jam dan Tanggal':(r:PartnershipRecord)=>r.service_at,Tindakan:(r:PartnershipRecord)=>r.action_type,
        Input:(r:PartnershipRecord)=>r.input_by_name,
    };
    const view = useSearchableTable(recap,columns,'Cari tindakan atau petugas',undefined,{key:'Jam dan Tanggal',descending:true});
    const today = useSearchableTable(recent,columns,'Cari input hari ini',undefined,{key:'Jam dan Tanggal',descending:true});
    const badgeInput = useRef<HTMLInputElement>(null);
    const form = useForm<PartnershipForm>({
        badge_file: null,
        action_type: '',
        service_at: default_service_at,
    });
    const { status } = usePage<{ status?: string }>().props;

    function chooseBadge(file: File | undefined) {
        form.clearErrors('badge_file');
        if (file && (file.size>8*1024*1024 || !['image/jpeg','image/png','image/webp'].includes(file.type))) {
            form.setError('badge_file','Gunakan JPG, PNG, atau WebP maksimal 8 MB.');
            if (badgeInput.current) badgeInput.current.value = '';
            form.setData('badge_file',null);
            return;
        }
        form.setData('badge_file', file ?? null);
    }

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!form.data.action_type) {
            form.setError('action_type','Pilih jenis tindakan.');
            return;
        }
        form.post(`/dashboard/police-partnership?unit=${unit_code}`, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                form.reset('badge_file', 'action_type');
                if (badgeInput.current) badgeInput.current.value = '';
            },
        });
    }

    function applyRange(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        router.get('/dashboard/police-partnership', {
            unit: unit_code,
            range: String(data.get('range') ?? 'week4'),
            from: String(data.get('from') ?? ''),
            to: String(data.get('to') ?? ''),
        }, { preserveScroll: true });
    }

    function deleteRecord(id: number) {
        if (window.confirm('Hapus data input Police ini?')) {
            router.post(`/dashboard/police-partnership/${id}/delete?unit=${unit_code}`, {}, { preserveScroll: true });
        }
    }

    return (
        <>
            <Head title="Police Partnership" />
            <AppShell>
                <main className="min-h-full w-full space-y-5 bg-background p-3 sm:p-4 lg:p-6">
                    <header className="flex flex-wrap items-end justify-between gap-4">
                        <div className="space-y-1">
                            <p className="text-muted-foreground flex items-center gap-2 text-sm"><ShieldPlus className="size-4" /> {unit_code === 'alta' ? 'Alta' : 'Roxwood'} Hospital</p>
                            <h1 className="text-2xl font-semibold tracking-tight">Police Partnership</h1>
                            <p className="text-muted-foreground text-sm">Catat tindakan medis untuk kerja sama Police dan tinjau rekap mingguan.</p>
                        </div>
                        <Link href={`/dashboard/police-partnership/recap?unit=${unit_code}`} className="border-border bg-input/30 hover:bg-input/50 inline-flex h-9 items-center gap-2 rounded-4xl border px-3 text-sm font-medium"><ClipboardList className="size-4" />Lihat Rekap Global</Link>
                    </header>

                    {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}

                    <div className="grid gap-5 xl:grid-cols-2">
                    <Card>
                        <div className="space-y-1 border-b px-6 pb-4">
                            <h2 className="flex items-center gap-2 font-semibold"><Camera className="size-4 text-primary" /> Input Police Action</h2>
                            <p className="text-muted-foreground text-sm">Unggah foto badge, pilih tindakan, dan isi waktu pelayanan.</p>
                        </div>
                        <CardContent className="pt-5">
                            <form onSubmit={submit} className="space-y-5">
                                <div className="grid gap-4 md:grid-cols-2">
                                    <label className="grid gap-2 text-sm font-medium md:col-span-2">
                                        Foto Badge Police <span className="text-destructive">*</span>
                                        <Input ref={badgeInput} required type="file" accept="image/jpeg,image/png,image/webp" onChange={(event) => void chooseBadge(event.target.files?.[0])} aria-invalid={!!form.errors.badge_file} />
                                        <span className="text-muted-foreground text-xs font-normal">JPG, PNG, atau WebP. Sistem akan mengompres gambar sebelum disimpan.</span>
                                        {form.errors.badge_file && <span className="text-destructive text-xs font-normal">{form.errors.badge_file}</span>}
                                    </label>
                                    <label className="grid gap-2 text-sm font-medium">
                                        Tanggal dan Jam <span className="text-destructive">*</span>
                                        <Input required type="datetime-local" value={form.data.service_at} onChange={(event) => form.setData('service_at', event.target.value)} aria-invalid={!!form.errors.service_at} />
                                        {form.errors.service_at && <span className="text-destructive text-xs font-normal">{form.errors.service_at}</span>}
                                    </label>
                                    <label className="grid gap-2 text-sm font-medium">
                                        Jenis Tindakan <span className="text-destructive">*</span>
                                        <FormSelect required value={form.data.action_type} onValueChange={selectedValue => form.setData('action_type', selectedValue)} className={nativeSelectClass()}>
                                            <option value="">Pilih tindakan</option><option value="Treatment">Treatment</option>
                                            <option value="Pertolongan Pertama">Pertolongan Pertama</option>
                                        </FormSelect>
                                    </label>
                                </div>
                                {form.errors.action_type && <p role="alert" className="text-destructive text-sm">{form.errors.action_type}</p>}
                                <div className="flex justify-end"><Button type="submit" disabled={form.processing}><BadgeCheck className="size-4" />{form.processing ? 'Menyimpan…' : 'Simpan Input'}</Button></div>
                            </form>
                        </CardContent>
                    </Card>

                    <Card>
                        <div className="space-y-1 border-b px-6 pb-4">
                            <h2 className="flex items-center gap-2 font-semibold"><ClipboardList className="size-4 text-primary" /> Personal Recap</h2>
                            <p className="text-muted-foreground text-sm">Rekap periode {period_start} sampai {period_end}.</p>
                        </div>
                        <CardContent className="space-y-4 pt-5">
                            <form onSubmit={applyRange} className="grid gap-3 sm:grid-cols-2 lg:grid-cols-[minmax(12rem,1fr)_minmax(10rem,1fr)_minmax(10rem,1fr)_auto]">
                                <label className="grid gap-1.5 text-sm font-medium">Periode
                                    <FormSelect name="range" defaultValue={range} className={nativeSelectClass()}>
                                        <option value="week1">3 minggu lalu</option><option value="week2">2 minggu lalu</option><option value="week3">Minggu lalu</option><option value="week4">Minggu ini</option><option value="custom">Rentang khusus</option>
                                    </FormSelect>
                                </label>
                                <label className="grid gap-1.5 text-sm font-medium">Dari tanggal<Input type="date" name="from" defaultValue={from} /></label>
                                <label className="grid gap-1.5 text-sm font-medium">Sampai tanggal<Input type="date" name="to" defaultValue={to} /></label>
                                <div className="flex items-end"><Button type="submit" variant="outline"><Search className="size-4" />Tampilkan</Button></div>
                            </form>
                            {view.controls}
                            <div className="min-w-0 rounded-xl border">
                                <Table className="w-full min-w-[42rem] text-left text-sm">
                                    <TableHeader className="bg-muted text-muted-foreground"><TableRow>{['Jam dan Tanggal','Foto Badge','Tindakan','Input','Aksi'].map(view.heading)}</TableRow></TableHeader>
                                    <TableBody className="divide-y">
                                        {view.total === 0 ? <TableRow><TableCell colSpan={5} className="text-muted-foreground px-4 py-8 text-center">Belum ada tindakan pada periode ini.</TableCell></TableRow> : view.rows.map((record) => <TableRow key={record.id} className="align-middle"><TableCell className="whitespace-nowrap px-4 py-3">{record.service_at}</TableCell><TableCell className="px-4 py-3">{record.badge_file_url ? <a href={record.badge_file_url} target="_blank" rel="noreferrer" className="text-primary underline">Lihat foto</a> : record.badge_file_legacy ? <span className="text-muted-foreground text-xs">Foto lama belum dimigrasikan</span> : '—'}</TableCell><TableCell className="px-4 py-3"><Badge variant="secondary">{record.action_type}</Badge></TableCell><TableCell className="whitespace-nowrap px-4 py-3">{record.input_by_name}</TableCell><TableCell className="px-4 py-3">{record.can_delete && <Button type="button" variant="outline" size="sm" className="text-destructive" onClick={() => deleteRecord(record.id)}><Trash2 className="size-4" />Hapus</Button>}</TableCell></TableRow>)}
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>
                    </div>

                    <Card>
                        <div className="space-y-1 border-b px-6 pb-4"><h2 className="flex items-center gap-2 font-semibold"><CalendarClock className="size-4 text-primary" /> Recent Entries</h2><p className="text-muted-foreground text-sm">Input unit ini hari ini.</p></div>
                        <CardContent className="pt-5">
                            {today.controls}
                            <Table>
                                <TableHeader><TableRow>{['Jam dan Tanggal','Foto Badge','Tindakan','Input','Aksi'].map(today.heading)}</TableRow></TableHeader>
                                <TableBody>{today.rows.map(record=><TableRow key={record.id}>
                                    <TableCell>{record.service_at}</TableCell>
                                    <TableCell>{record.badge_file_url ? <a className="text-primary underline" href={record.badge_file_url} target="_blank" rel="noreferrer">Lihat foto</a> :
                                        record.badge_file_legacy ? 'Foto lama belum tersedia' : '—'}</TableCell>
                                    <TableCell>{record.action_type}</TableCell>
                                    <TableCell>{record.input_by_name}</TableCell>
                                    <TableCell>{record.can_delete && <Button type="button" variant="outline" size="sm" className="text-destructive" onClick={()=>deleteRecord(record.id)}>
                                        <Trash2 className="size-4" />Hapus</Button>}</TableCell>
                                </TableRow>)}</TableBody>
                            </Table>
                            {!today.total && <p className="text-muted-foreground py-6 text-center text-sm">Tidak ada input yang cocok.</p>}
                        </CardContent>
                    </Card>
                </main>
            </AppShell>
        </>
    );
}
