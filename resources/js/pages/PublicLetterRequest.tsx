import { HospitalPicker } from '@/components/hospital';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { FileText } from 'lucide-react';
import { useEffect, useState } from 'react';

import { FileUploadCompact } from '@/components/examples/c-file-upload-3';
import { Alert, AlertDescription } from '@/components/reui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';

type Recipient = { id: number; name: string; role: string; division: string };

export default function PublicLetterRequest({ recipients }: { recipients: Recipient[] }) {
    const { status } = usePage<{ status?: string }>().props;
    const form = useForm({
        institution_name: '', letter_code: '', sender_name: '', sender_phone: '',
        target_user_id: '', appointment_date: '', appointment_time: '', meeting_topic: '',
        notes: '', attachments: [] as File[], attachment_content: '',
    });
    const [hasImages, setHasImages] = useState(false);
    const [autoCode, setAutoCode] = useState(true);
    const [previewVersion, setPreviewVersion] = useState(0);
    const [previewError, setPreviewError] = useState('');
    const { setData } = form;
    const institution = form.data.institution_name.trim();

    useEffect(() => {
        if (!autoCode) return;
        setPreviewError('');
        setData('letter_code', '');
        if (!institution) return;
        const controller = new AbortController();
        const timer = window.setTimeout(async () => {
            try {
                const query = new URLSearchParams({ institution_name: institution });
                const response = await fetch(`/public/letter-request/code?${query}`, {
                    signal: controller.signal,
                    headers: { Accept: 'application/json' },
                });
                if (!response.ok) throw new Error('Preview unavailable');
                const result: { code: string } = await response.json();
                if (!controller.signal.aborted) setData('letter_code', result.code);
            } catch {
                if (!controller.signal.aborted) setPreviewError('Nomor otomatis belum tersedia. Coba lagi atau isi manual.');
            }
        }, 400);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [autoCode, institution, previewVersion, setData]);
    const fields = [
        ['institution_name', 'Nama Instansi', 160],
        ['sender_name', 'Nama', 160],
        ['sender_phone', 'Nomor HP IC', 64],
    ] as const;
    return (
        <main className="bg-background min-h-svh px-3 py-6 sm:px-6 sm:py-12">
            <Head title="Institution Meeting Request" /><div className="mb-5"><HospitalPicker destination="letter" /></div>
            <div className="mx-auto max-w-3xl space-y-5">
                <div className="flex items-start gap-3">
                    <span className="bg-primary/10 text-primary flex size-11 shrink-0 items-center justify-center rounded-xl"><FileText className="size-5" /></span>
                    <div><h1 className="text-xl font-semibold sm:text-2xl">Institution Meeting Request</h1>
                        <p className="text-muted-foreground text-sm">Submit a meeting request for hospital management.</p></div>
                </div>
                {status && <Alert><AlertDescription>{status}</AlertDescription></Alert>}
                <Card>
                    <div className="space-y-1 px-6"><h2 className="font-semibold">Letter and Meeting Details</h2>
                        <p className="text-muted-foreground text-sm">Enter the letter information and meeting schedule.</p></div>
                    <CardContent>
                        <form className="space-y-5" onSubmit={e => {
                            e.preventDefault();
                            form.transform((data) => ({ ...data, letter_code: autoCode ? '' : data.letter_code }));
                            form.post('/public/letter-request', { forceFormData: true, onSuccess: () => { form.reset(); setHasImages(false); setAutoCode(true); } });
                        }}>
                            <div className="grid gap-4 sm:grid-cols-2">
                                {fields.map(([key, label, max]) => <div key={key} className="space-y-2">
                                    <Label htmlFor={key}>{label}<span className="text-destructive"> *</span></Label>
                                    <Input id={key} value={form.data[key]} maxLength={max} required
                                        onChange={e => form.setData(key, e.target.value)} />
                                    {form.errors[key] && <p className="text-destructive text-sm">{form.errors[key]}</p>}
                                </div>)}
                                <div className="space-y-2">
                                    <Label htmlFor="letter-code">Nomor Surat</Label>
                                    <div className="flex gap-2">
                                        <Input id="letter-code" className="min-w-0" maxLength={32}
                                            value={form.data.letter_code} placeholder="Otomatis jika dikosongkan"
                                            onChange={e => { setAutoCode(e.target.value.trim() === ''); setData('letter_code', e.target.value); }} />
                                        <Button type="button" variant="outline" onClick={() => { setAutoCode(true); setPreviewVersion(v => v + 1); }}>Auto</Button>
                                    </div>
                                    <p className="text-muted-foreground text-xs">{previewError || 'Nomor otomatis ditetapkan saat surat disimpan dan dapat diubah manual.'}</p>
                                    {form.errors.letter_code && <p className="text-destructive text-sm">{form.errors.letter_code}</p>}
                                </div>
                                <div className="space-y-2">
                                    <Label htmlFor="target">Ingin Menemui *</Label>
                                    <FormSelect id="target" required className={nativeSelectClass()}
                                        value={form.data.target_user_id} onValueChange={selectedValue => form.setData('target_user_id', selectedValue)}>
                                        <option value="">Pilih tujuan</option>
                                        {recipients.map(r => <option key={r.id} value={r.id}>{r.name} — {r.role} — {r.division}</option>)}
                                    </FormSelect>
                                    {form.errors.target_user_id && <p className="text-destructive text-sm">{form.errors.target_user_id}</p>}
                                </div>
                                <div className="space-y-2"><Label htmlFor="date">Tanggal Temu *</Label>
                                    <Input id="date" type="date" required value={form.data.appointment_date} onChange={e => form.setData('appointment_date', e.target.value)} />
                                    {form.errors.appointment_date && <p className="text-destructive text-sm">{form.errors.appointment_date}</p>}</div>
                            </div>
                            <div className="space-y-2"><Label htmlFor="topic">Perihal / Agenda Pertemuan *</Label>
                                <Textarea id="topic" required maxLength={255} value={form.data.meeting_topic} onChange={e => form.setData('meeting_topic', e.target.value)} />
                                {form.errors.meeting_topic && <p className="text-destructive text-sm">{form.errors.meeting_topic}</p>}</div>
                            <div className="space-y-2"><Label htmlFor="time">Jam Temu *</Label>
                                <Input id="time" type="time" required value={form.data.appointment_time} onChange={e => form.setData('appointment_time', e.target.value)} />
                                {form.errors.appointment_time && <p className="text-destructive text-sm">{form.errors.appointment_time}</p>}</div>
                            <div className="space-y-2"><Label htmlFor="notes">Catatan Tambahan</Label>
                                <Textarea id="notes" maxLength={10000} placeholder="Contoh: membawa proposal kerja sama" value={form.data.notes} onChange={e => form.setData('notes', e.target.value)} /></div>
                            <div className="space-y-2"><Label>Lampiran Surat Masuk &amp; Surat Keramaian</Label>
                                <FileUploadCompact multiple maxFiles={10} maxSize={1024 * 1024}
                                    accept=".pdf,.doc,.docx,.txt,.jpg,.jpeg,.png" buttonLabel="Pilih lampiran"
                                    emptyText="PDF, DOC, DOCX, TXT, JPG, PNG · maks. 1 MB per file"
                                    onFilesChange={items => {
                                        const files = items.map(i => i.file).filter((f): f is File => f instanceof File);
                                        form.setData('attachments', files);
                                        setHasImages(files.some(f => /\.(jpe?g|png)$/i.test(f.name)));
                                    }} />
                                {form.errors.attachments && <p className="text-destructive text-sm">{form.errors.attachments}</p>}</div>
                            {hasImages && <div className="space-y-2"><Label htmlFor="content">Isi Surat Lengkap *</Label>
                                <p className="text-muted-foreground text-sm">Untuk lampiran foto, ketik ulang isi surat lengkap.</p>
                                <Textarea id="content" required maxLength={100000} value={form.data.attachment_content} onChange={e => form.setData('attachment_content', e.target.value)} />
                                {form.errors.attachment_content && <p className="text-destructive text-sm">{form.errors.attachment_content}</p>}</div>}
                            <Button type="submit" disabled={form.processing || recipients.length === 0}>{form.processing ? 'Mengirim surat…' : 'Kirim Surat'}</Button>
                        </form>
                    </CardContent>
                </Card>
                <Link href="/login" className="text-muted-foreground text-sm underline">Back to Login</Link>
            </div>
        </main>
    );
}
