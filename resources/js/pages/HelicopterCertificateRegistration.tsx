import { HospitalName } from '@/components/hospital';
import { useSearchableTable } from '@/components/table-pagination';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { BadgeCheck, CalendarClock, CircleAlert, Download, Plane, Users } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Textarea } from '@/components/ui/textarea';

type RegistrationWindow = {
    starts_epoch: number;
    ends_epoch: number;
    id: number;
    starts_at: string;
    ends_at: string;
    max_slots: number;
    min_position: string | null;
    registrations_count: number;
    is_open: boolean;
    is_latest: boolean;
};

type RegistrationEntry = {
    id: number;
    status: 'registered' | 'approved' | 'rejected' | 'cancelled';
    registered_at: string | null;
    cancellation_reason: string | null;
    window_starts_at: string | null;
    window_ends_at: string | null;
};

type RegistrationPeriod = { id: number; label: string };
type Applicant = {
    id: number;
    full_name: string;
    position: string;
    division: string;
    registered_at: string | null;
    status: RegistrationEntry['status'];
    can_cancel: boolean;
};
type Cancellation = {
    full_name: string;
    position: string;
    division: string;
    registered_at: string | null;
    cancelled_at: string | null;
    reason: string | null;
};

const positionLabels: Record<string, string> = {
    trainee: 'Trainee',
    paramedic: 'Paramedic',
    co_asst: 'Co. Assistant',
    general_practitioner: 'General Practitioner',
    specialist: 'Specialist',
};

const statusLabels: Record<RegistrationEntry['status'], string> = {
    registered: 'Registered',
    approved: 'Approved',
    rejected: 'Rejected',
    cancelled: 'Cancelled',
};

function RegistrationCountdown({ period }: { period: RegistrationWindow }) {
    const [now,setNow]=useState(()=>Math.floor(Date.now()/1000));
    const target=period.is_open ? period.ends_epoch+1 : period.starts_epoch;
    useEffect(()=>{
        if (!period.is_latest || (!period.is_open && Date.now()/1000>=period.ends_epoch)) return;
        const timer=setInterval(()=>{
            const time=Math.floor(Date.now()/1000);
            setNow(time);
            if (time>=target) {
                clearInterval(timer);
                router.reload({only:['window','registration','can_register','is_eligible','applicants','cancellations']});
            }
        },1000);
        return ()=>clearInterval(timer);
    },[period.id,period.is_latest,period.is_open,period.ends_epoch,target]);
    const left=target-now;
    if (!period.is_latest || left<=0) return null;
    return <InfoValue label={period.is_open?'Pendaftaran ditutup dalam':'Pendaftaran dibuka dalam'}
        value={Math.floor(left/86400)+' hari '+Math.floor(left/3600%24)+' jam '+Math.floor(left/60%60)+' menit '+left%60+' detik'} />;
}

function registrationTime(value:string|null) {
    return value ? Date.parse(value+' GMT+0700') : 0;
}

export default function HelicopterCertificateRegistration({
    full_name,
    position,
    division,
    unit_code,
    window,
    registration,
    periods,
    selected_period_id,
    applicants,
    cancellations,
    is_eligible,
    can_register,
}: {
    full_name: string;
    position: string;
    division: string;
    unit_code: string;
    window: RegistrationWindow | null;
    registration: RegistrationEntry | null;
    periods: RegistrationPeriod[];
    selected_period_id: number | null;
    applicants: Applicant[];
    cancellations: Cancellation[];
    is_eligible: boolean;
    can_register: boolean;
}) {
    const registrationForm = useForm({ action: 'register' });
    const cancelForm = useForm({ cancellation_reason: '' });
    const { status } = usePage<{ status?: string }>().props;
    const [cancelTarget, setCancelTarget] = useState<Applicant | null>(null);
    const reasonBytes=new TextEncoder().encode(cancelForm.data.cancellation_reason.trim()).length;
    const roster=useSearchableTable(applicants,{
        Nama:a=>a.full_name,Jabatan:a=>positionLabels[a.position] ?? a.position,Divisi:a=>a.division,
        'Waktu Daftar':a=>registrationTime(a.registered_at),Status:a=>statusLabels[a.status],
    },'Cari pendaftar, jabatan, atau divisi',a=>[a.registered_at],{key:'Waktu Daftar',descending:false},25);
    const history=useSearchableTable(cancellations,{
        Nama:a=>a.full_name,Jabatan:a=>positionLabels[a.position] ?? a.position,Divisi:a=>a.division,
        'Waktu Daftar':a=>registrationTime(a.registered_at),'Waktu Batal':a=>registrationTime(a.cancelled_at),Alasan:a=>a.reason,
    },'Cari pembatalan atau alasan',a=>[a.registered_at,a.cancelled_at],{key:'Waktu Batal',descending:true},25);
    const periodIndex = periods.findIndex((period) => period.id === selected_period_id);
    const remainingSlots = window ? Math.max(0, window.max_slots - window.registrations_count) : 0;
    const isRegistered = registration?.status === 'registered';
    const requiredPosition = window?.min_position ? positionLabels[window.min_position] ?? window.min_position : null;
    const currentPosition = positionLabels[position] ?? position.replaceAll('_', ' ');

    function submitRegistration(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        registrationForm.transform((data) => ({ ...data, period_id: selected_period_id }));
        registrationForm.post('/dashboard/heli-certificate-registration');
    }

    function submitCancellation(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!cancelTarget || !reasonBytes || reasonBytes>500 || cancelForm.processing) return;
        cancelForm.post(`/dashboard/heli-certificate-registration/${cancelTarget.id}/cancel`, {
            onSuccess: () => {
                setCancelTarget(null);
                cancelForm.reset();
            },
        });
    }

    function changePeriod(periodId: string) {
        router.get('/dashboard/heli-certificate-registration', { period: periodId }, { preserveScroll: true });
    }

    function exportApplicants(short=false) {
        const contents = short ? ['Daftar Pendaftar Sertifikat Heli','',
            ...roster.rows.map((a,i)=>String(i+1).padStart(2,'0')+'. '+a.full_name+' - '+(positionLabels[a.position] ?? a.position)),''].join('\n') : [
            'HELICOPTER CERTIFICATE REGISTRATION',
            window ? `Period: ${window.starts_at} - ${window.ends_at} WIB` : 'Period: unavailable',
            `Registered: ${applicants.length}/${window?.max_slots ?? 0}`,
            '',
            '#\tName\tPosition\tDivision\tRegistered at\tStatus',
            ...applicants.map((applicant, index) => `${index + 1}\t${applicant.full_name}\t${applicant.position}\t${applicant.division}\t${applicant.registered_at ?? '—'}\t${statusLabels[applicant.status]}`),
        ].join('\n');
        const objectUrl = URL.createObjectURL(new Blob([contents], { type: 'text/plain;charset=utf-8' }));
        const anchor = document.createElement('a');
        anchor.href = objectUrl;
        const stamp=new Intl.DateTimeFormat('sv-SE',{timeZone:'Asia/Jakarta',dateStyle:'short',timeStyle:'medium'}).format(new Date()).replace(' ','_').replaceAll(':','-');
        anchor.download = short ? 'daftar_pendaftar_sertifikat_heli_'+stamp+'.txt' : `heli-registration-${selected_period_id ?? 'period'}.txt`;
        anchor.click();
        URL.revokeObjectURL(objectUrl);
    }

    return (
        <>
            <Head title="Heli Certificate Registration" />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <section className="flex flex-wrap items-start justify-between gap-4">
                        <div>
                            <p className="text-muted-foreground flex items-center gap-2 text-sm"><Plane className="size-4" /> <HospitalName /> Hospital</p>
                            <h1 className="mt-1 text-2xl font-semibold tracking-tight">Helicopter Certificate Registration</h1>
                            <p className="text-muted-foreground mt-1 text-sm">Registration for the medical helicopter certificate.</p>
                        </div>
                        <Badge variant={window?.is_open ? 'default' : 'secondary'}>{window?.is_open ? 'Registration Open' : 'Registration Closed'}</Badge>
                    </section>

                    {status && <div role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800 dark:border-emerald-900 dark:bg-emerald-950/40 dark:text-emerald-200">{status}</div>}
                    {registrationForm.errors.action && <div role="alert" className="rounded-xl border border-destructive/30 bg-destructive/5 px-4 py-3 text-sm text-destructive">{registrationForm.errors.action}</div>}

                    <Card>
                        <CardContent className="flex flex-wrap items-end justify-between gap-4">
                            <div className="grid gap-1.5 text-sm font-medium">
                                <label htmlFor="registration-period">Registration Period</label>
                                <FormSelect id="registration-period" value={selected_period_id ?? ''} onValueChange={selectedValue => changePeriod(selectedValue)} disabled={periods.length === 0} className={nativeSelectClass("min-w-48")}>
                                    {periods.length === 0 ? <option value="">No periods available</option> : periods.map((period) => <option key={period.id} value={period.id}>{period.label}</option>)}
                                </FormSelect>
                            </div>
                            <div className="flex items-center gap-2">
                                <Button type="button" variant="outline" disabled={periodIndex <= 0} onClick={() => changePeriod(String(periods[periodIndex - 1]?.id))}>Previous</Button>
                                <Button type="button" variant="outline" disabled={periodIndex < 0 || periodIndex >= periods.length - 1} onClick={() => changePeriod(String(periods[periodIndex + 1]?.id))}>Next</Button>
                            </div>
                        </CardContent>
                    </Card>

                    <div className="grid gap-5 xl:grid-cols-[minmax(0,1.4fr)_minmax(18rem,0.8fr)]">
                        <Card>
                            <CardContent className="space-y-5">
                                <h2 className="flex items-center gap-2 font-semibold"><CalendarClock className="size-5 text-primary" /> Registration Information</h2>
                                {window ? (
                                    <>
                                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border bg-muted/20 p-4">
                                            <p className="font-semibold">{window.registrations_count}/{window.max_slots} Registered</p>
                                            <Badge variant={window.is_open ? 'default' : 'secondary'}>{window.is_open ? 'Open' : 'Closed'}</Badge>
                                        </div>
                                        <dl className="grid gap-4 sm:grid-cols-2">
                                            <RegistrationCountdown period={window} />
                                            <InfoValue label="Registration starts" value={`${window.starts_at} WIB`} />
                                            <InfoValue label="Registration ends" value={`${window.ends_at} WIB`} />
                                            <InfoValue label="Maximum applicants" value={`${window.max_slots} people`} />
                                            <InfoValue label="Minimum position" value={requiredPosition ?? 'All positions'} />
                                        </dl>
                                        {!window.is_open && <Notice icon={<CalendarClock className="mt-0.5 size-4 shrink-0" />} text="Registration for this period is closed." />}
                                        {!window.is_latest && <Notice icon={<CalendarClock className="mt-0.5 size-4 shrink-0" />} text="This is a previous registration period. Select the latest period to register." />}
                                        {window.is_open && !is_eligible && <Notice icon={<CircleAlert className="mt-0.5 size-4 shrink-0" />} text={`Your current position (${currentPosition}) does not meet the minimum requirement${requiredPosition ? ` of ${requiredPosition}` : ''}.`} warning />}
                                        {window.is_open && remainingSlots === 0 && <Notice icon={<CircleAlert className="mt-0.5 size-4 shrink-0" />} text="All places for this period have been filled." warning />}
                                        {isRegistered && <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-4"><div><p className="font-medium">You are registered for this period.</p><p className="text-muted-foreground mt-1 text-sm">Submitted {registration?.registered_at ?? 'date unavailable'}</p></div><RegistrationStatus status={registration!.status} /></div>}
                                        {can_register && <form onSubmit={submitRegistration} className="space-y-2"><Button type="submit" disabled={registrationForm.processing}>{registrationForm.processing ? 'Submitting…' : 'Register for Helicopter Certificate'}</Button><p className="text-muted-foreground text-xs">Your staff profile will be used to submit this registration.</p></form>}
                                    </>
                                ) : (
                                    <div className="flex gap-3 rounded-xl border border-dashed p-5"><CircleAlert className="text-muted-foreground mt-0.5 size-5 shrink-0" /><div><h2 className="font-semibold">No registration period is available</h2><p className="text-muted-foreground mt-1 text-sm">There are no helicopter certificate registration periods to display.</p></div></div>
                                )}
                            </CardContent>
                        </Card>

                        <Card>
                            <CardContent className="space-y-4">
                                <h2 className="flex items-center gap-2 font-semibold"><BadgeCheck className="size-5 text-primary" /> Applicant Profile</h2>
                                <dl className="divide-y">
                                    <ProfileValue label="Full name" value={full_name} />
                                    <ProfileValue label="Position" value={currentPosition} />
                                    <ProfileValue label="Division" value={division} />
                                    <ProfileValue label="Unit" value={unit_code.toUpperCase()} />
                                </dl>
                                {registration && <div className="rounded-xl border p-4"><div className="flex items-center justify-between gap-3"><p className="font-medium">Your registration</p><RegistrationStatus status={registration.status} /></div><p className="text-muted-foreground mt-2 text-sm">Submitted {registration.registered_at ?? 'date unavailable'}</p>{registration.cancellation_reason && <p className="mt-2 text-sm">Cancellation reason: {registration.cancellation_reason}</p>}</div>}
                            </CardContent>
                        </Card>
                    </div>

                    <Card className="gap-0 overflow-hidden py-0">
                        <CardContent className="flex flex-wrap items-center justify-between gap-3 border-b p-4">
                            <div><h2 className="font-semibold">Registered Applicants</h2><p className="text-muted-foreground mt-1 text-sm">{applicants.length} people</p></div>
                            <Button type="button" variant="outline" disabled={!roster.total} onClick={()=>exportApplicants(true)}><Download /> Ekspor halaman ini</Button>
                            <Button type="button" variant="outline" onClick={()=>exportApplicants()} disabled={applicants.length === 0}><Download /> Ekspor lengkap</Button>
                        </CardContent>
                        <CardContent className="p-0">
                            <div className="p-4">{roster.controls}</div>
                            <div className="max-w-full min-w-0">
                                <Table className="w-full min-w-[900px] border-collapse text-left text-sm">
                                    <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300"><TableRow>{['#','Nama','Jabatan','Divisi','Waktu Daftar','Status','Aksi'].map(roster.heading)}</TableRow></TableHeader>
                                    <TableBody>
                                        {roster.rows.map((applicant, index) => <TableRow key={applicant.id} className="border-b last:border-b-0 hover:bg-muted/40"><TableCell className="whitespace-nowrap px-3 py-3">{roster.offset + index + 1}</TableCell><TableCell className="whitespace-nowrap px-3 py-3 font-medium">{applicant.full_name}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{positionLabels[applicant.position] ?? applicant.position}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{applicant.division}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{applicant.registered_at ?? '—'}</TableCell><TableCell className="whitespace-nowrap px-3 py-3"><RegistrationStatus status={applicant.status} /></TableCell><TableCell className="whitespace-nowrap px-3 py-3">{applicant.can_cancel ? <Button type="button" size="sm" variant="destructive" onClick={() => {cancelForm.reset();cancelForm.clearErrors();setCancelTarget(applicant);}}>Cancel</Button> : '—'}</TableCell></TableRow>)}
                                        {!roster.total && <TableRow><TableCell colSpan={7} className="text-muted-foreground px-4 py-12 text-center">No applicants are registered for this period.</TableCell></TableRow>}
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>

                    <Card className="gap-0 overflow-hidden py-0">
                        <CardContent className="border-b p-4"><h2 className="font-semibold">Cancellation History</h2><p className="text-muted-foreground mt-1 text-sm">{cancellations.length} entries</p></CardContent>
                        <CardContent className="p-0">
                            <div className="p-4">{history.controls}</div>
                            <div className="max-w-full min-w-0">
                                <Table className="w-full min-w-[760px] border-collapse text-left text-sm">
                                    <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300"><TableRow>{['Nama','Jabatan','Divisi','Waktu Daftar','Waktu Batal','Alasan'].map(history.heading)}</TableRow></TableHeader>
                                    <TableBody>
                                        {history.rows.map((item, index) => <TableRow key={`${item.full_name}-${item.cancelled_at}-${index}`} className="border-b last:border-b-0"><TableCell className="whitespace-nowrap px-3 py-3 font-medium">{item.full_name}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{positionLabels[item.position] ?? item.position}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{item.division}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{item.registered_at ?? '—'}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{item.cancelled_at ?? '—'}</TableCell><TableCell className="whitespace-nowrap px-3 py-3">{item.reason ?? '—'}</TableCell></TableRow>)}
                                        {!history.total && <TableRow><TableCell colSpan={6} className="text-muted-foreground px-4 py-10 text-center">No cancellations for this period.</TableCell></TableRow>}
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>
                </main>
            </AppShell>

            <Dialog open={cancelTarget !== null} onOpenChange={(open) => { if (!open) { setCancelTarget(null); cancelForm.reset(); } }}>
                <DialogContent>
                    <form onSubmit={submitCancellation} className="space-y-5">
                        <DialogHeader><DialogTitle>Cancel Registration</DialogTitle><DialogDescription>Enter a reason for cancelling {cancelTarget?.full_name ?? 'this registration'}.</DialogDescription></DialogHeader>
                        <label className="grid gap-2 text-sm font-medium">Cancellation reason<Textarea required rows={3} maxLength={500} value={cancelForm.data.cancellation_reason} onChange={(event) => cancelForm.setData('cancellation_reason', event.target.value)} /><span className={reasonBytes>500?'text-destructive':'text-muted-foreground'}>{reasonBytes} / 500 byte</span>{cancelForm.errors.cancellation_reason && <span className="text-destructive text-xs font-normal">{cancelForm.errors.cancellation_reason}</span>}</label>
                        <DialogFooter><Button type="button" variant="outline" onClick={() => setCancelTarget(null)}>Back</Button><Button type="submit" variant="destructive" disabled={cancelForm.processing || !reasonBytes || reasonBytes>500}>{cancelForm.processing ? 'Cancelling…' : 'Confirm Cancellation'}</Button></DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </>
    );
}

function InfoValue({ label, value }: { label: string; value: string }) {
    return <div className="rounded-xl border bg-muted/20 p-4"><dt className="text-muted-foreground text-xs font-medium uppercase tracking-wide">{label}</dt><dd className="mt-1 font-semibold">{value}</dd></div>;
}

function Notice({ icon, text, warning = false }: { icon: React.ReactNode; text: string; warning?: boolean }) {
    return <div className={`flex gap-3 rounded-xl border p-4 text-sm ${warning ? 'border-amber-200 bg-amber-50 text-amber-900 dark:border-amber-900 dark:bg-amber-950/40 dark:text-amber-100' : 'border-sky-200 bg-sky-50 text-sky-900 dark:border-sky-900 dark:bg-sky-950/40 dark:text-sky-100'}`}>{icon}<p>{text}</p></div>;
}

function ProfileValue({ label, value }: { label: string; value: string }) {
    return <div className="flex justify-between gap-4 py-3 text-sm"><dt className="text-muted-foreground">{label}</dt><dd className="text-right font-medium">{value}</dd></div>;
}

function RegistrationStatus({ status }: { status: RegistrationEntry['status'] }) {
    const variant = status === 'approved' ? 'default' : status === 'rejected' ? 'destructive' : 'secondary';
    return <Badge variant={variant}>{statusLabels[status] ?? status}</Badge>;
}
