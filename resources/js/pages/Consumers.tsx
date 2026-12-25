import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell, TableFooter } from '@/components/ui/table';
import { Head, Link, useForm } from '@inertiajs/react';
import { Search, UsersRound } from 'lucide-react';
import { useState } from 'react';

import { ConsumerProfileSync } from '@/components/consumer-profile-sync';
import { ConsumerTransactionActions } from '@/components/consumer-transaction-actions';
import { IdentityDetailDialog } from '@/components/identity-detail-dialog';
import { PageHeading } from '@/components/reui/page-heading';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type ConsumerTransaction = {
    id: number;
    identity_id: number | null;
    transaction_date: string;
    consumer_id: string;
    legacy_name: string | null;
    consumer_name: string | null;
    date_of_birth: string | null;
    phone_number: string | null;
    gender: string | null;
    fingerprint: string | null;
    job: string | null;
    medic_name: string;
    position: string;
    bandage: number;
    ifaks: number;
    medicine: number;
    total_items: number;
    total_price: number;
};

type ConsumerTotals = {
    bandage: number;
    ifaks: number;
    medicine: number;
    total_items: number;
    total_price: number;
};

type Props = {
    transactions: ConsumerTransaction[];
    totals: ConsumerTotals;
    search: string;
    from: string;
    to: string;
    page: number;
    per_page: number;
    total: number;
    page_count: number;
    unit: string;
    can_choose_unit: boolean;
    can_manual: boolean;
    can_import: boolean;
    can_sync_profiles: boolean;
    range: string;
    searched: boolean;
    filter_error: string | null;
    today: string;
    medics: { id: number; name: string; position: string }[];
    packages: { id: number; name: string; price: number; bandage_qty: number; ifaks_qty: number; painkiller_qty: number; category: string }[];
};

const money = new Intl.NumberFormat('en-US');

function positionLabel(position: string) {
    return position.split('_').map((word) => word.charAt(0).toUpperCase() + word.slice(1)).join(' ');
}

function pageHref(page: number, props: Props) {
    const query = new URLSearchParams();
    if (props.search) query.set('search', props.search);
    if (props.from) query.set('from', props.from);
    if (props.to) query.set('to', props.to);
    if (props.range) query.set('range', props.range);
    if (props.searched) query.set('submitted', '1');
    query.set('per_page', String(props.per_page));
    query.set('page', String(page));
    query.set('unit', props.unit);
    return `/dashboard/consumers?${query.toString()}`;
}

function NameCorrectionDialog({ unit, oldName, close }: { unit: string; oldName: string; close: () => void }) {
    const form = useForm({ unit, old_name: oldName, new_name: '' });
    return <Dialog open onOpenChange={open => { if (!open) close(); }}>
        <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader><DialogTitle>Koreksi Nama Konsumen</DialogTitle><DialogDescription>Nama lama pada seluruh transaksi yang cocok di unit ini akan diperbarui.</DialogDescription></DialogHeader>
            <form className="grid gap-4" onSubmit={e => { e.preventDefault(); form.post('/dashboard/consumers/name-correction', { onSuccess: close }); }}>
                <label className="grid gap-1.5 text-sm font-medium">Nama lama<Input value={oldName} readOnly /></label>
                <label className="grid gap-1.5 text-sm font-medium">Nama baru<Input required minLength={2} maxLength={100} value={form.data.new_name} onChange={e => form.setData('new_name', e.target.value)} /></label>
                {Object.values(form.errors).map((error, i) => <p key={i} role="alert" className="text-destructive text-sm">{error}</p>)}
                <DialogFooter><Button type="button" variant="outline" onClick={close}>Batal</Button><Button type="submit" disabled={form.processing || !form.data.new_name.trim()}>Konfirmasi koreksi</Button></DialogFooter>
            </form>
        </DialogContent>
    </Dialog>;
}

export default function Consumers(props: Props) {
    const [range, setRange] = useState(props.range);
    const [correctionName, setCorrectionName] = useState<string | null>(null);
    const [identityId, setIdentityId] = useState<number | null>(null);
    const period = new Intl.DateTimeFormat('id-ID', { dateStyle: 'long', timeZone: 'Asia/Jakarta' });
    const first = props.total === 0 ? 0 : (props.page - 1) * props.per_page + 1;
    const last = Math.min(props.page * props.per_page, props.total);

    return (
        <>
            <Head title="Consumers" />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <PageHeading icon={<UsersRound className="size-6" aria-hidden="true" />}
                        organization={props.unit === 'alta' ? 'Alta Hospital' : 'Roxwood Hospital'}
                        title="Consumers" description="Browse pharmacy consumer transactions and purchase details." />
                    <div className="flex flex-wrap items-center gap-2">
                        {props.can_sync_profiles && <ConsumerProfileSync key={props.unit} unit={props.unit} />}
                        {(props.can_manual || props.can_import) && <ConsumerTransactionActions key={props.unit} unit={props.unit} today={props.today} medics={props.medics} packages={props.packages} canManual={props.can_manual} canImport={props.can_import} />}
                    </div>
                    {props.can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
                        {['roxwood', 'alta'].map(unit => <Link key={unit} href={pageHref(1, { ...props, unit })}
                            className={props.unit === unit ? 'bg-primary text-primary-foreground rounded-full px-4 py-2 text-sm' : 'border-border rounded-full border px-4 py-2 text-sm'}>
                            {unit === 'alta' ? 'Alta' : 'Roxwood'}
                        </Link>)}
                    </nav>}

                    <Card className="gap-0 overflow-hidden py-0">
                        <CardContent className="border-b p-4 sm:p-5">
                            <h2 className="text-lg font-semibold">Consumer Transactions</h2>
                            <p className="text-muted-foreground mt-1 text-sm">Legacy consumer names remain visible as originally recorded.</p>
                            <form method="get" action="/dashboard/consumers" className="mt-5 grid gap-3 sm:grid-cols-2 xl:grid-cols-[minmax(18rem,1fr)_auto_auto_auto_auto_auto] xl:items-end">
                                <input type="hidden" name="unit" value={props.unit} />
                                <input type="hidden" name="submitted" value="1" />
                                <label className="grid gap-1.5 text-sm font-medium">Search transactions
                                    <Input name="search" defaultValue={props.search} placeholder="Consumer ID, medic name, or legacy name" />
                                </label>
                                <label className="grid gap-1.5 text-sm font-medium">Rentang tanggal
                                    <FormSelect name="range" value={range} onValueChange={selectedValue => setRange(selectedValue)} className={nativeSelectClass()}>
                                        <option value="">Pilih rentang tanggal</option>
                                        <option value="all">Seluruh tanggal</option><option value="this_week">Minggu Ini</option>
                                        <option value="last_week">Minggu Lalu</option><option value="2_weeks">2 Minggu Lalu</option>
                                        <option value="3_weeks">3 Minggu Lalu</option><option value="custom">Custom</option>
                                    </FormSelect>
                                </label>
                                {range === 'custom' && <>
                                    <label className="grid gap-1.5 text-sm font-medium">From date<Input required type="date" name="from" defaultValue={props.from} /></label>
                                    <label className="grid gap-1.5 text-sm font-medium">To date<Input required type="date" name="to" defaultValue={props.to} /></label>
                                </>}
                                <label className="grid gap-1.5 text-sm font-medium">Rows
                                    <FormSelect name="per_page" defaultValue={props.per_page} className={nativeSelectClass()}>
                                        {[10, 25, 50, 100].map((size) => <option key={size} value={size}>{size}</option>)}
                                    </FormSelect>
                                </label>
                                <Button type="submit" variant="outline"><Search /> Search</Button>
                                <Button type="button" variant="ghost" render={<Link href={`/dashboard/consumers?unit=${props.unit}`} />}>Reset</Button>
                            </form>
                            {!props.filter_error && props.from && props.to && (
                                <p className="text-muted-foreground mt-3 text-sm">
                                    Periode hasil pencarian {period.format(new Date(props.from))} – {period.format(new Date(props.to))} (WIB)
                                </p>
                            )}
                            {props.filter_error && <p role="alert" className="text-destructive mt-3 text-sm">{props.filter_error}</p>}
                        </CardContent>
                        <CardContent className="p-0">
                            <div className="max-w-full min-w-0">
                                <Table className="w-full min-w-[2050px] border-collapse text-left text-sm">
                                    <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300">
                                        <TableRow>{['#', 'Date', 'Citizen ID', 'Consumer Name', 'Date of Birth', 'Phone Number', 'Gender', 'Fingerprint', 'Job', 'Legacy Name', 'Medic Name', 'Position', 'Bandage', 'IFAK', 'Medicine', 'Total Items', 'Total Price'].map((heading) => <TableHead key={heading} className="whitespace-nowrap border-b border-r px-3 py-3 last:border-r-0">{heading}</TableHead>)}</TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {props.transactions.length ? props.transactions.map((transaction, index) => <TableRow key={transaction.id} className="border-b last:border-b-0 hover:bg-muted/40">
                                            <TableCell className="whitespace-nowrap px-3 py-3">{(props.page - 1) * props.per_page + index + 1}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.transaction_date}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 font-medium">{transaction.identity_id ?
                                                <Button variant="link" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 text-primary underline" onClick={() => setIdentityId(transaction.identity_id)}>{transaction.consumer_id}</Button> : transaction.consumer_id}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.consumer_name ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.date_of_birth ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.phone_number ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.gender ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.fingerprint ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.job ?? '—'}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.legacy_name ?? '—'}{transaction.legacy_name && props.can_import && <Button type="button" variant="ghost" size="sm" onClick={() => setCorrectionName(transaction.legacy_name)}>Koreksi</Button>}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.medic_name}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{positionLabel(transaction.position)}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.bandage}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.ifaks}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.medicine}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.total_items}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">${money.format(transaction.total_price)}</TableCell>
                                        </TableRow>) : <TableRow><TableCell colSpan={17} className="text-muted-foreground px-4 py-12 text-center">{props.searched ? 'No consumer transactions found.' : 'Pilih filter atau masukkan pencarian untuk menampilkan transaksi.'}</TableCell></TableRow>}
                                    </TableBody>
                                    <TableFooter className="bg-muted/40 font-semibold">
                                        <TableRow><TableCell colSpan={12} className="px-3 py-3">Filtered total</TableCell><TableCell className="px-3 py-3">{props.totals.bandage}</TableCell><TableCell className="px-3 py-3">{props.totals.ifaks}</TableCell><TableCell className="px-3 py-3">{props.totals.medicine}</TableCell><TableCell className="px-3 py-3">{props.totals.total_items}</TableCell><TableCell className="px-3 py-3">${money.format(props.totals.total_price)}</TableCell></TableRow>
                                    </TableFooter>
                                </Table>
                            </div>
                            <div className="text-muted-foreground flex flex-wrap items-center justify-between gap-3 border-t p-4 text-sm">
                                <span>Showing {first} to {last} of {props.total} transactions</span>
                                <nav aria-label="Pagination" className="flex items-center gap-2">
                                    <Button variant="outline" size="sm" disabled={props.page <= 1} render={<Link href={pageHref(1, props)} />}>First</Button>
                                    <Button variant="outline" size="sm" disabled={props.page <= 1} render={<Link href={pageHref(Math.max(1, props.page - 1), props)} />}>Previous</Button>
                                    <span>Page {props.page} of {props.page_count}</span>
                                    <Button variant="outline" size="sm" disabled={props.page >= props.page_count} render={<Link href={pageHref(Math.min(props.page_count, props.page + 1), props)} />}>Next</Button>
                                    <Button variant="outline" size="sm" disabled={props.page >= props.page_count} render={<Link href={pageHref(props.page_count, props)} />}>Last</Button>
                                </nav>
                            </div>
                        </CardContent>
                    </Card>
                    {correctionName && <NameCorrectionDialog key={correctionName} unit={props.unit} oldName={correctionName} close={() => setCorrectionName(null)} />}
                    {identityId !== null && <IdentityDetailDialog key={identityId} id={identityId} unit={props.unit} close={() => setIdentityId(null)} />}
                </main>
            </AppShell>
        </>
    );
}
