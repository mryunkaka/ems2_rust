import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, router, useForm, usePage } from '@inertiajs/react';
import { type FormEvent } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Textarea } from '@/components/ui/textarea';
import { eventDate } from '@/lib/event-date';

type Event = { id: number; name: string; date: string; location: string | null; description: string | null };
type Status = { total: number; male: number; female: number; registered: boolean; last_action: string | null; last_reason: string | null; last_at: string | null };
type Props = { events: Event[]; selected: number | null; registration: Status | null };

export default function EventRegistration({ events, selected, registration: status }: Props) {
    const event = events.find(item => item.id === selected);
    const { status: message } = usePage<{ status?: string }>().props;
    const form = useForm({ event_id: selected ?? 0, action: status?.registered ? 'cancel' : 'register', reason: '' });
    const needsReason = !!status?.registered || status?.last_action === 'cancelled';
    function submit(e: FormEvent) {
        e.preventDefault();
        if (!event) return;
        form.transform(data => ({ ...data, event_id: event.id, action: status?.registered ? 'cancel' : 'register' }));
        form.post('/dashboard/event-registration', { onSuccess: () => form.reset('reason') });
    }
    return <>
        <Head title="Event Registration" />
        <AppShell><main className="mx-auto w-full max-w-3xl space-y-4">
            <header><h1 className="text-2xl font-semibold">Event Registration</h1>
                <p className="text-muted-foreground text-sm">Daftar, lihat status, atau batalkan keikutsertaan Anda pada event.</p></header>
            {message && <p role="status" className="rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-sm text-emerald-800">{message}</p>}
            {(events.length > 1 || (!event && events.length > 0)) && <label className="grid gap-2 text-sm">Event
                    <FormSelect className={nativeSelectClass()} value={selected ?? ''} onValueChange={selectedValue => {
                        form.reset();
                        router.get('/dashboard/event-registration', { id: selectedValue });
                    }}>{!event && <option value="">Pilih event aktif</option>}{events.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}</FormSelect>
                </label>}
            {!event || !status ? <Card><CardContent className="text-muted-foreground">{events.length === 0 ? 'Saat ini tidak ada event aktif yang tersedia. Silakan hubungi pengelola event.' : 'Event yang dipilih tidak tersedia.'}</CardContent></Card> : <>
                <Card><CardContent><h2 className="font-semibold">{event.name}</h2></CardContent><CardContent className="space-y-3">
                    <p className="text-muted-foreground text-sm">{eventDate(event.date)} · {event.location || '—'}</p>
                    {event.description && <p className="whitespace-pre-line text-sm">{event.description}</p>}
                    <div className="bg-muted/50 rounded-xl p-3 text-sm">Peserta aktif {status.total} orang · Laki-laki {status.male} · Perempuan {status.female}</div>
                </CardContent></Card>
                <Card><CardContent><h2 className="font-semibold">Status Pendaftaran Anda</h2></CardContent><CardContent>
                    <form onSubmit={submit} className="space-y-3">
                        <p className="whitespace-pre-line text-sm">{status.registered ? 'Anda terdaftar sebagai peserta aktif event ini.' :
                            status.last_action === 'cancelled' ? `Pendaftaran sebelumnya dibatalkan pada ${status.last_at ?? '—'}. ${status.last_reason ?? ''}` : 'Anda belum terdaftar pada event ini.'}</p>
                        {needsReason && <label className="grid gap-2 text-sm">{status.registered ? 'Alasan pembatalan' : 'Alasan daftar ulang'} *
                            <Textarea required rows={3} placeholder={status.registered ? 'Jelaskan alasan Anda membatalkan pendaftaran.' : 'Jelaskan alasan Anda ingin mendaftar kembali.'} maxLength={1000} value={form.data.reason} onChange={e => form.setData('reason', e.target.value)} />
                            {form.errors.reason && <span className="text-destructive">{form.errors.reason}</span>}
                        </label>}
                        {form.errors.action && <p className="text-destructive text-sm">{form.errors.action}</p>}
                        {form.errors.event_id && <p className="text-destructive text-sm">{form.errors.event_id}</p>}
                        <Button type="submit" variant={status.registered ? 'destructive' : 'default'} disabled={form.processing || (needsReason && !form.data.reason.trim())}>
                            {status.registered ? 'Batalkan Pendaftaran' : needsReason ? 'Daftar Kembali' : 'Daftar Event'}
                        </Button>
                    </form>
                </CardContent></Card>
            </>}
        </main></AppShell>
    </>;
}
