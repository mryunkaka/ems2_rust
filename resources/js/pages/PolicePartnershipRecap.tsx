import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell, TableFooter } from '@/components/ui/table';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { BadgeCheck, Banknote, CalendarClock, Download, FileImage, ListFilter, ShieldPlus, Wallet } from 'lucide-react';
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';

type RecapRow = {
    input_by_user_id: number | null;
    input_by_name: string;
    total_input: number;
    total_badges: number;
    received_amount: number;
    pending_amount: number;
    paid_count: number;
    pending_count: number;
    status: 'paid' | 'partial' | 'pending';
    paid_by: string | null;
};

type DetailRow = {
    id: number;
    service_at: string;
    action_type: string;
    amount: number;
    status: string;
    badge_file_url: string | null;
    badge_file_legacy: boolean;
};

type UserOption = { id: number; full_name: string; role: string };

type Props = {
    rows: RecapRow[];
    totals: { total_input: number; total_badges: number; total_amount: number };
    range: string;
    from: string;
    to: string;
    period_start: string;
    period_end: string;
    unit_code: string;
    can_manage: boolean;
    can_choose_unit: boolean;
};

type PricingData = { from: string; to: string; unit_code: string; pricing_mode: string; total_amount: number };
type PayData = { input_by_user_id: number | null; input_by_name: string; from: string; to: string; unit_code: string; pay_method: 'direct' | 'titip'; titip_user_id: number | null };

const money = new Intl.NumberFormat('id-ID');

export default function PolicePartnershipRecap({ rows, totals, range, from, to, period_start, period_end, unit_code, can_manage, can_choose_unit }: Props) {
    const { status } = usePage<{ status?: string }>().props;
    const view = useSearchableTable(rows,{
        'Nama Medis':r=>r.input_by_name,'Total Input':r=>r.total_input,'Total Foto Badge':r=>r.total_badges,
        'Hasil Diterima':r=>r.received_amount,Status:r=>r.status==='paid'?'Dibayar':r.status==='partial'?'Sebagian':'Pending',
        'Dibayar Oleh':r=>r.paid_by,
    },'Cari medis, status, atau pembayar',undefined,{key:'Hasil Diterima',descending:true});
    const [detailTarget, setDetailTarget] = useState<RecapRow | null>(null);
    const [details, setDetails] = useState<DetailRow[]>([]);
    const [detailBusy, setDetailBusy] = useState(false);
    const [detailError, setDetailError] = useState(false);
    const [payTarget, setPayTarget] = useState<RecapRow | null>(null);
    const [recipientQuery, setRecipientQuery] = useState('');
    const [recipientOptions, setRecipientOptions] = useState<UserOption[]>([]);
    const [recipientBusy, setRecipientBusy] = useState(false);
    const [pricingOpen, setPricingOpen] = useState(false);
    const pricingForm = useForm<PricingData>({ from: period_start, to: period_end, unit_code, pricing_mode: 'per_qty', total_amount: 0 });
    const payForm = useForm<PayData>({ input_by_user_id: null, input_by_name: '', from: period_start, to: period_end, unit_code, pay_method: 'direct', titip_user_id: null });

    const detailRequest = useRef<AbortController | null>(null);
    const recipientRequest = useRef<AbortController | null>(null);

    useEffect(() => () => {
        detailRequest.current?.abort();
        recipientRequest.current?.abort();
    }, [unit_code, period_start, period_end]);

    function closeDetails() {
        detailRequest.current?.abort();
        setDetailTarget(null);
    }

    function resetRecipient() {
        recipientRequest.current?.abort();
        setRecipientBusy(false);
        setRecipientOptions([]);
        setRecipientQuery('');
    }

    function changeMethod(method: PayData['pay_method']) {
        resetRecipient();
        payForm.setData({ ...payForm.data, pay_method: method, titip_user_id: null });
        payForm.clearErrors('titip_user_id');
    }

    function applyFilters(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        router.get('/dashboard/police-partnership/recap', {
            range: String(data.get('range') ?? 'week3'),
            from: String(data.get('from') ?? ''),
            to: String(data.get('to') ?? ''),
            unit: String(data.get('unit') ?? unit_code),
        }, { preserveScroll: true });
    }

    async function openDetails(row: RecapRow) {
        detailRequest.current?.abort();
        const controller = new AbortController();
        detailRequest.current = controller;
        setDetailTarget(row);
        setDetails([]);
        setDetailError(false);
        setDetailBusy(true);
        const query = new URLSearchParams({ range, from, to, unit: unit_code, name: row.input_by_name });
        try {
            const response = await fetch(`/dashboard/police-partnership/recap/${row.input_by_user_id ?? 0}/details?${query}`, { signal: controller.signal, credentials: 'same-origin', headers: { Accept: 'application/json' } });
            if (!response.ok) throw new Error('Gagal memuat detail.');
            const data = await response.json() as DetailRow[];
            if (!controller.signal.aborted) setDetails(data);
        } catch {
            if (controller.signal.aborted) return;
            setDetails([]);
            setDetailError(true);
        } finally {
            if (!controller.signal.aborted) setDetailBusy(false);
        }
    }

    function openPricing() {
        pricingForm.setData({ from: period_start, to: period_end, unit_code, pricing_mode: 'per_qty', total_amount: 0 });
        setPricingOpen(true);
    }

    function submitPricing(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        pricingForm.post('/dashboard/police-partnership/recap/pricing', { preserveScroll: true, onSuccess: () => { setPricingOpen(false); pricingForm.reset(); } });
    }

    function openPayment(row: RecapRow) {
        setPayTarget(row);
        resetRecipient();
        payForm.clearErrors();
        payForm.setData({ input_by_user_id: row.input_by_user_id, input_by_name: row.input_by_name, from: period_start, to: period_end, unit_code, pay_method: 'direct', titip_user_id: null });
    }

    async function searchRecipient(value: string) {
        recipientRequest.current?.abort();
        setRecipientOptions([]);
        setRecipientQuery(value);
        payForm.setData('titip_user_id', null);
        if (value.trim().length < 2) { setRecipientBusy(false); return; }
        const controller = new AbortController();
        recipientRequest.current = controller;
        setRecipientBusy(true);
        try {
            const response = await fetch(`/dashboard/police-partnership/users?q=${encodeURIComponent(value)}&unit=${unit_code}`, { signal: controller.signal, credentials: 'same-origin', headers: { Accept: 'application/json' } });
            if (!response.ok) throw new Error('Search unavailable');
            const data = await response.json() as UserOption[];
            if (!controller.signal.aborted) setRecipientOptions(data);
        } catch {
            if (!controller.signal.aborted) setRecipientOptions([]);
        } finally {
            if (!controller.signal.aborted) setRecipientBusy(false);
        }
    }

    function submitPayment(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (payForm.data.pay_method === 'titip' && !payForm.data.titip_user_id) return;
        payForm.post('/dashboard/police-partnership/recap/payment', {
            preserveScroll: true,
            onSuccess: () => { setPayTarget(null); payForm.reset(); },
        });
    }

    const exportUrl = `/dashboard/police-partnership/recap/export?${new URLSearchParams({ range: 'custom', from: period_start, to: period_end, unit: unit_code })}`;

    return (
        <>
            <Head title="Police Partnership Recap" />
            <AppShell>
                <main className="min-h-full w-full space-y-5 bg-background p-3 sm:p-4 lg:p-6">
                    <header className="flex flex-wrap items-end justify-between gap-4">
                        <div className="space-y-1">
                            <p className="text-muted-foreground flex items-center gap-2 text-sm"><ShieldPlus className="size-4" /> {unit_code === 'alta' ? 'Alta' : 'Roxwood'}</p>
                            <h1 className="text-2xl font-semibold tracking-tight">Police Partnership Recap</h1>
                            <p className="text-muted-foreground text-sm">{period_start} – {period_end}</p>
                        </div>
                        <div className="flex flex-wrap gap-2">
                            {can_manage && <Button type="button" variant="outline" onClick={openPricing}><Banknote className="size-4" />Edit Pricing</Button>}
                            {can_manage && <a href={exportUrl} className={buttonVariants({ variant: "outline" })}><Download className="size-4" />Export Excel</a>}
                            <Link href={`/dashboard/police-partnership?unit=${unit_code}`} className={buttonVariants()}><ShieldPlus className="size-4" />New Entry</Link>
                        </div>
                    </header>

                    {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">{status}</div>}

                    <Card><CardContent className="pt-5">
                        <form onSubmit={applyFilters} className="grid gap-3 sm:grid-cols-2 lg:grid-cols-[minmax(11rem,1fr)_minmax(10rem,1fr)_minmax(10rem,1fr)_minmax(9rem,1fr)_auto]">
                            <label className="grid gap-1.5 text-sm font-medium">Date Range<FormSelect name="range" defaultValue={range} className={nativeSelectClass()}><option value="today">Hari Ini</option><option value="yesterday">Kemarin</option><option value="last7">7 Hari Terakhir</option><option value="month1">Bulan Ini</option><option value="week1">3 Minggu Lalu</option><option value="week2">2 Minggu Lalu</option><option value="week3">Minggu Lalu</option><option value="week4">Minggu Ini</option><option value="custom">Custom</option></FormSelect></label>
                            <label className="grid gap-1.5 text-sm font-medium">Tanggal Awal<Input type="date" name="from" defaultValue={from} /></label>
                            <label className="grid gap-1.5 text-sm font-medium">Tanggal Akhir<Input type="date" name="to" defaultValue={to} /></label>
                            {can_choose_unit && <label className="grid gap-1.5 text-sm font-medium">Unit<FormSelect name="unit" defaultValue={unit_code} className={nativeSelectClass()}><option value="roxwood">Roxwood</option><option value="alta">Alta</option></FormSelect></label>}
                            {!can_choose_unit && <input type="hidden" name="unit" value={unit_code} />}
                            <div className="flex items-end"><Button type="submit" variant="outline"><ListFilter className="size-4" />Terapkan</Button></div>
                        </form>
                    </CardContent></Card>

                    <section className="grid gap-4 sm:grid-cols-3">
                        <Metric icon={<ClipboardIcon />} label="Jumlah Input" value={money.format(totals.total_input)} />
                        <Metric icon={<FileImage className="size-5" />} label="Total Foto Badge" value={money.format(totals.total_badges)} />
                        <Metric icon={<Wallet className="size-5" />} label="Total Nilai Kerja Sama" value={`$${money.format(totals.total_amount)}`} />
                    </section>

                    <Card>
                        <div className="space-y-1 border-b px-6 pb-4"><h2 className="font-semibold">Daftar Input Police</h2><p className="text-muted-foreground text-sm">Klik detail untuk melihat tindakan dan foto badge per medis.</p></div>
                        <CardContent className="pt-5">
                            {view.controls}
                            <div className="min-w-0 rounded-xl border">
                                <Table className="w-full min-w-[68rem] text-left text-sm">
                                    <TableHeader className="bg-muted text-muted-foreground"><TableRow>{['#','Nama Medis','Total Input','Total Foto Badge','Hasil Diterima','Status','Dibayar Oleh','Aksi'].map(view.heading)}</TableRow></TableHeader>
                                    <TableBody className="divide-y">
                                        {view.total === 0 ? <TableRow><TableCell colSpan={8} className="text-muted-foreground px-4 py-10 text-center">Belum ada data pada rentang ini.</TableCell></TableRow> : view.rows.map((row, index) => <TableRow key={`${row.input_by_user_id ?? row.input_by_name}-${index}`}>
                                            <TableCell className="px-4 py-3">{view.offset + index + 1}</TableCell><TableCell className="whitespace-nowrap px-4 py-3 font-medium">{row.input_by_name}</TableCell><TableCell className="px-4 py-3">{row.total_input}</TableCell><TableCell className="px-4 py-3">{row.total_badges}</TableCell><TableCell className="whitespace-nowrap px-4 py-3">${money.format(row.received_amount)}</TableCell>
                                            <TableCell className="px-4 py-3"><Badge variant={row.status === 'paid' ? 'default' : 'secondary'}>{row.status === 'paid' ? 'Dibayar' : row.status === 'partial' ? 'Sebagian' : 'Pending'}</Badge></TableCell><TableCell className="px-4 py-3">{row.paid_by ?? '—'}</TableCell>
                                            <TableCell className="px-4 py-3"><div className="flex flex-wrap gap-2"><Button size="sm" variant="outline" onClick={() => void openDetails(row)}>Detail</Button>{can_manage && row.pending_count > 0 && <Button size="sm" onClick={() => openPayment(row)}><Wallet className="size-3.5" />Bayar</Button>}</div></TableCell>
                                        </TableRow>)}
                                    </TableBody>
                                    <TableFooter className="border-t bg-muted/30 font-semibold"><TableRow><TableCell colSpan={2} className="px-4 py-3 text-right">Total periode</TableCell><TableCell className="px-4 py-3">{totals.total_input}</TableCell><TableCell className="px-4 py-3">{totals.total_badges}</TableCell><TableCell className="px-4 py-3">${money.format(totals.total_amount)}</TableCell><TableCell colSpan={3} /></TableRow></TableFooter>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>
                </main>
            </AppShell>

            <Dialog open={!!detailTarget} onOpenChange={(open) => { if (!open) closeDetails(); }}>
                <DialogContent className="max-w-5xl">
                    <DialogHeader><DialogTitle>Detail Input Police{detailTarget ? ` · ${detailTarget.input_by_name}` : ''}</DialogTitle><DialogDescription>Detail tindakan, nilai, status pembayaran, dan foto badge pada periode terpilih.</DialogDescription></DialogHeader>
                    <div className="min-w-0 rounded-xl border"><Table containerClassName="max-h-[60vh] overflow-auto" className="w-full min-w-[42rem] text-left text-sm"><TableHeader className="sticky top-0 bg-muted text-muted-foreground"><TableRow><TableHead className="px-4 py-3">Jam dan Tanggal</TableHead><TableHead className="px-4 py-3">Tindakan</TableHead><TableHead className="px-4 py-3">Hasil</TableHead><TableHead className="px-4 py-3">Status</TableHead><TableHead className="px-4 py-3">Foto Badge</TableHead></TableRow></TableHeader><TableBody className="divide-y">{detailBusy ? <TableRow><TableCell colSpan={5} className="text-muted-foreground px-4 py-8 text-center">Memuat detail…</TableCell></TableRow> : detailError ? <TableRow><TableCell colSpan={5} role="alert" className="text-destructive px-4 py-8 text-center">Gagal memuat detail. Tutup dan coba lagi.</TableCell></TableRow> : details.length === 0 ? <TableRow><TableCell colSpan={5} className="text-muted-foreground px-4 py-8 text-center">Tidak ada data pada filter ini.</TableCell></TableRow> : details.map((row) => <TableRow key={row.id}><TableCell className="whitespace-nowrap px-4 py-3">{row.service_at}</TableCell><TableCell className="px-4 py-3">{row.action_type}</TableCell><TableCell className="px-4 py-3">${money.format(row.amount)}</TableCell><TableCell className="px-4 py-3"><Badge variant={row.status === 'paid' ? 'default' : 'secondary'}>{row.status}</Badge></TableCell><TableCell className="px-4 py-3">{row.badge_file_url ? <a className="text-primary inline-flex items-center gap-1 underline" href={row.badge_file_url} target="_blank" rel="noreferrer"><FileImage className="size-4" />Lihat Foto</a> : row.badge_file_legacy ? <span className="text-muted-foreground text-xs">Foto lama belum dimigrasikan</span> : '—'}</TableCell></TableRow>)}</TableBody></Table></div>
                    <DialogFooter><Button type="button" variant="outline" onClick={closeDetails}>Tutup</Button></DialogFooter>
                </DialogContent>
            </Dialog>

            <Dialog open={pricingOpen} onOpenChange={setPricingOpen}>
                <DialogContent className="sm:max-w-lg">
                    <DialogHeader><DialogTitle>Edit Harga Kerja Sama Police</DialogTitle><DialogDescription>Per Qty menerapkan nilai yang sama ke setiap input. Mode minggu/bulan membagi total ke seluruh input pada rentang terpilih.</DialogDescription></DialogHeader>
                    <form onSubmit={submitPricing} className="space-y-4">
                        <p className="text-muted-foreground rounded-xl border bg-muted/30 p-3 text-sm">Periode {period_start} – {period_end} · {unit_code}</p>
                        <p role="alert" className="text-destructive text-sm">Perubahan harga mengembalikan status seluruh input pada periode ini ke Pending dan menghapus catatan pembayaran.</p>
                        <label className="grid gap-1.5 text-sm font-medium">Mode Harga<FormSelect value={pricingForm.data.pricing_mode} onValueChange={selectedValue => pricingForm.setData('pricing_mode', selectedValue)} className={nativeSelectClass()}><option value="per_qty">Per Qty / Per Input</option><option value="per_week">Per Minggu</option><option value="per_month">Per Bulan</option></FormSelect></label>
                        <label className="grid gap-1.5 text-sm font-medium">Total<Input type="number" min="0" step="1" value={pricingForm.data.total_amount} onChange={(event) => pricingForm.setData('total_amount', Number(event.target.value))} /></label>
                        {pricingForm.errors.total_amount && <p role="alert" className="text-destructive text-sm">{pricingForm.errors.total_amount}</p>}
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setPricingOpen(false)}>Batal</Button><Button type="submit" disabled={pricingForm.processing}><BadgeCheck className="size-4" />{pricingForm.processing ? 'Menyimpan…' : 'Simpan Harga'}</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={!!payTarget} onOpenChange={(open) => { if (!open) setPayTarget(null); }}>
                <DialogContent className="sm:max-w-lg">
                    <DialogHeader><DialogTitle>Konfirmasi Pembayaran Police</DialogTitle><DialogDescription>Periksa target dan metode pembayaran sebelum memproses.</DialogDescription></DialogHeader>
                    {payTarget && <form onSubmit={submitPayment} className="space-y-4">
                        <div className="rounded-xl border bg-muted/30 p-4"><p className="text-muted-foreground text-sm">Target Pembayaran</p><p className="font-semibold">{payTarget.input_by_name}</p><p className="mt-1 text-lg font-bold">${money.format(payTarget.pending_amount)}</p></div>
                        <label className="grid gap-1.5 text-sm font-medium">Metode Pembayaran<FormSelect value={payForm.data.pay_method} onValueChange={selectedValue => changeMethod(selectedValue as PayData['pay_method'])} className={nativeSelectClass()}><option value="direct">Langsung Dibayar</option><option value="titip">Titip ke user</option></FormSelect></label>
                        {payForm.data.pay_method === 'titip' && <div className="space-y-2"><label className="grid gap-1.5 text-sm font-medium">Titip ke Siapa<Input value={recipientQuery} onChange={(event) => void searchRecipient(event.target.value)} placeholder="Cari nama medis…" autoComplete="off" /></label>{recipientBusy && <p className="text-muted-foreground text-xs">Mencari user…</p>}{recipientOptions.length > 0 && <div className="max-h-40 overflow-auto rounded-xl border">{recipientOptions.map((option) => <Button variant="ghost" key={option.id} type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 hover:bg-muted flex w-full items-center justify-between gap-3 px-3 py-2 text-left text-sm" onClick={() => { payForm.setData('titip_user_id', option.id); setRecipientQuery(option.full_name); setRecipientOptions([]); }}><span>{option.full_name}</span><span className="text-muted-foreground text-xs">{option.role}</span></Button>)}</div>}{payForm.data.pay_method === 'titip' && !payForm.data.titip_user_id && <p className="text-destructive text-xs">Pilih satu user dari hasil pencarian.</p>}</div>}
                        {payForm.errors.titip_user_id && <p role="alert" className="text-destructive text-sm">{payForm.errors.titip_user_id}</p>}
                        {payForm.errors.input_by_name && <p role="alert" className="text-destructive text-sm">{payForm.errors.input_by_name}</p>}{payForm.errors.input_by_user_id && <p role="alert" className="text-destructive text-sm">{payForm.errors.input_by_user_id}</p>}
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setPayTarget(null)}>Batal</Button><Button type="submit" disabled={payForm.processing || (payForm.data.pay_method === 'titip' && !payForm.data.titip_user_id)}><BadgeCheck className="size-4" />{payForm.processing ? 'Memproses…' : 'Proses Pembayaran'}</Button></DialogFooter>
                    </form>}
                </DialogContent>
            </Dialog>
        </>
    );
}

function Metric({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
    return <Card><CardContent className="flex items-center justify-between gap-4 pt-5"><div><p className="text-muted-foreground text-sm">{label}</p><p className="mt-1 text-2xl font-bold">{value}</p></div><span className="bg-primary/10 text-primary flex size-11 items-center justify-center rounded-xl">{icon}</span></CardContent></Card>;
}

function ClipboardIcon() { return <CalendarClock className="size-5" />; }
