import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Head, Link, useForm } from '@inertiajs/react';
import { ArrowLeft, Plus, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState, type FormEvent } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { FileUploadCompact } from '@/components/examples/c-file-upload-3';
import { Autocomplete, AutocompleteContent, AutocompleteEmpty, AutocompleteInput, AutocompleteItem, AutocompleteList } from '@/components/reui/autocomplete';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import type { FileWithPreview } from '@/hooks/use-file-upload';

type StaffOption = { id: number; full_name: string; position: string };
type ExistingRecord = {
    id: number; patient_name: string; patient_citizen_id: string | null; patient_occupation: string | null;
    patient_dob: string | null; patient_phone: string | null; patient_gender: string | null;
    patient_address: string | null; patient_status: string | null; ktp_exists: boolean;
    medical_result_html: string; doctor_id: number | null; operasi_type: string;
    jenis_operasi: string | null; assistant_ids: number[]; historical_assistants: string[];
};
type MedicalRecordForm = {
    patient_name: string;
    patient_citizen_id: string;
    patient_occupation: string;
    patient_dob: string;
    patient_phone: string;
    patient_gender: string;
    patient_address: string;
    patient_status: string;
    ktp_file: File | null;
    visum_letter_file: File | null;
    supporting_image_files: File[];
    medical_result_html: string;
    doctor_id: string;
    operasi_type: string;
    jenis_operasi: string;
    assistant_ids: number[];
};

const positionLabels: Record<string, string> = {
    co_asst: 'Co. Asst',
    paramedic: 'Paramedic',
    general_practitioner: 'Dokter Umum',
    specialist: 'Dokter Spesialis',
};

function requiresMajorOperation(name: string) {
    const normalized = name.toLowerCase();
    return normalized.includes('orif') || normalized.includes('open reduction internal fixation');
}

function todayInJakarta() {
    const parts = new Intl.DateTimeFormat('en', { timeZone: 'Asia/Jakarta', year: 'numeric', month: '2-digit', day: '2-digit' }).formatToParts(new Date());
    const part = (type: Intl.DateTimeFormatPartTypes) => parts.find((item) => item.type === type)?.value ?? '';
    return `${part('year')}-${part('month')}-${part('day')}`;
}

const draftFields = ['patient_name', 'patient_citizen_id', 'patient_occupation', 'patient_dob', 'patient_phone', 'patient_gender', 'patient_address', 'patient_status', 'medical_result_html', 'doctor_id', 'operasi_type', 'jenis_operasi'] as const;
const draftLifetime = 7 * 24 * 60 * 60 * 1000;

function safeDraftHtml(html: string) {
    const template = document.createElement('template');
    template.innerHTML = html;
    const result = document.createElement('div');
    const allowed = new Set(['H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'P', 'DIV', 'SPAN', 'UL', 'OL', 'LI', 'STRONG', 'B', 'EM', 'I', 'U', 'S', 'STRIKE', 'BR', 'A']);
    function copy(node: Node, parent: Node) {
        if (node.nodeType === Node.TEXT_NODE) {
            parent.appendChild(document.createTextNode(node.textContent ?? ''));
        } else if (node instanceof HTMLElement && !['SCRIPT', 'STYLE'].includes(node.tagName)) {
            let target = parent;
            if (allowed.has(node.tagName) || node.tagName === 'FONT') {
                const element = document.createElement(node.tagName === 'FONT' ? 'span' : node.tagName.toLowerCase());
                if (node.tagName === 'A') {
                    const href = safeMedicalLink(node.getAttribute('href') ?? '');
                    if (href) element.setAttribute('href', href);
                }
                if (node.tagName === 'FONT') {
                    const color = node.getAttribute('color') ?? '';
                    if (/^#[0-9a-f]{3,8}$/i.test(color)) element.style.color = color;
                }
                if (['left', 'center', 'right', 'justify'].includes(node.style.textAlign)) element.style.textAlign = node.style.textAlign;
                for (const property of ['color', 'backgroundColor'] as const) {
                    if (/^(#[0-9a-f]{3,8}|rgb\([\d, %]+\))$/i.test(node.style[property])) element.style[property] = node.style[property];
                }
                parent.appendChild(element);
                target = element;
            }
            node.childNodes.forEach((child) => copy(child, target));
        }
    }
    template.content.childNodes.forEach((node) => copy(node, result));
    return result.innerHTML;
}

function safeMedicalLink(value: string) {
    try {
        const url = new URL(value);
        return ['https:', 'http:'].includes(url.protocol) && !url.username && !url.password && value.length <= 2048 ? url.href : '';
    } catch { return ''; }
}

export default function MedicalRecordCreate({ options, template_html, record = null, private: isPrivate = false, draft_scope }: {
    options: { doctors: StaffOption[]; assistants: StaffOption[] };
    template_html: string;
    record?: ExistingRecord | null;
    private?: boolean;
    draft_scope?: number;
}) {
    const form = useForm<MedicalRecordForm>({
        patient_name: record?.patient_name ?? '', patient_citizen_id: record?.patient_citizen_id ?? '', patient_occupation: record?.patient_occupation ?? 'Civilian', patient_dob: record?.patient_dob ?? '',
        patient_phone: record?.patient_phone ?? '', patient_gender: record?.patient_gender ?? '', patient_address: record?.patient_address ?? 'INDONESIA', patient_status: record?.patient_status ?? '',
        ktp_file: null, visum_letter_file: null, supporting_image_files: [], medical_result_html: record?.medical_result_html ?? template_html, doctor_id: record?.doctor_id ? String(record.doctor_id) : '',
        operasi_type: requiresMajorOperation(record?.jenis_operasi ?? '') ? 'major' : record?.operasi_type ?? 'minor', jenis_operasi: record?.jenis_operasi ?? '', assistant_ids: record?.assistant_ids ?? [],
    });
    const [assistantSlots, setAssistantSlots] = useState(() => (record?.assistant_ids.length ? record.assistant_ids : [null, null]).map((id, key) => ({ key, id })));
    const [nextAssistantSlot, setNextAssistantSlot] = useState(assistantSlots.length);
    const editorRef = useRef<HTMLDivElement>(null);
    const editorSelection = useRef<Range | null>(null);
    const draftKey = !record && draft_scope ? `medical-record-draft:${document.documentElement.dataset.hospital}:${draft_scope}:${isPrivate ? 'private' : 'standard'}` : null;
    const [draftReady, setDraftReady] = useState(false);
    const [draftNotice, setDraftNotice] = useState('');
    const draftCleared = useRef(false);
    const errors = form.errors as Record<string, string | undefined>;
    const fieldClass = 'grid gap-1.5 text-sm font-medium';
    const error = (key: string) => errors[key] && <span className="text-destructive text-xs font-normal">{errors[key]}</span>;
    const doctorOptions = options.doctors.filter((person) => person.position !== 'co_asst' || form.data.operasi_type === 'minor');
    const selectedDoctor = options.doctors.find((person) => String(person.id) === form.data.doctor_id);

    useEffect(() => {
        if (editorRef.current) editorRef.current.innerHTML = record?.medical_result_html ?? template_html;
    }, [record, template_html]);

    useEffect(() => {
        function rememberSelection() {
            const selection = window.getSelection();
            if (selection?.rangeCount && editorRef.current?.contains(selection.anchorNode) && editorRef.current.contains(selection.focusNode)) {
                editorSelection.current = selection.getRangeAt(0).cloneRange();
            }
        }
        document.addEventListener('selectionchange', rememberSelection);
        return () => document.removeEventListener('selectionchange', rememberSelection);
    }, []);

    useEffect(() => {
        if (!draftKey) return;
        try {
            const saved = JSON.parse(localStorage.getItem(draftKey) ?? 'null') as { savedAt?: number; fields?: Record<string, unknown>; assistants?: unknown } | null;
            if (saved && typeof saved.savedAt === 'number' && Date.now() - saved.savedAt >= 0 && Date.now() - saved.savedAt < draftLifetime && saved.fields) {
                const restored: Partial<MedicalRecordForm> = {};
                for (const field of draftFields) {
                    const value = saved.fields[field];
                    if (typeof value === 'string' && value.length <= 100000) restored[field] = field === 'medical_result_html' ? safeDraftHtml(value) : value;
                }
                if (restored.doctor_id && !options.doctors.some((person) => String(person.id) === restored.doctor_id)) restored.doctor_id = '';
                const ids = Array.isArray(saved.assistants) ? [...new Set(saved.assistants.filter((id): id is number => typeof id === 'number' && options.assistants.some((person) => person.id === id)))].slice(0, 10) : [];
                restored.assistant_ids = ids;
                form.setData((current) => ({ ...current, ...restored }));
                setAssistantSlots((ids.length ? ids : [null, null]).map((id, key) => ({ key, id })));
                setNextAssistantSlot(ids.length || 2);
                if (restored.medical_result_html && editorRef.current) editorRef.current.innerHTML = restored.medical_result_html;
                setDraftNotice('Rancangan tersimpan dipulihkan. Pilih kembali berkas lampiran.');
            } else if (saved) {
                localStorage.removeItem(draftKey);
            }
        } catch { /* Storage may be unavailable or contain an invalid draft. */ }
        setDraftReady(true);
        // The draft is loaded once when this form opens.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [draftKey]);

    useEffect(() => {
        if (!draftKey || !draftReady || draftCleared.current) return;
        const timer = window.setTimeout(() => {
            if (draftCleared.current) return;
            const data = form.data;
            if (!data.patient_name && !data.patient_citizen_id && !data.patient_dob && !data.patient_phone &&
                !data.patient_gender && !data.patient_status && data.patient_occupation === 'Civilian' &&
                data.patient_address === 'INDONESIA' && !data.doctor_id && !data.assistant_ids.length &&
                data.medical_result_html === template_html && !data.jenis_operasi && data.operasi_type === 'minor') return;
            const fields = Object.fromEntries(draftFields.map((field) => [field, data[field]]));
            try {
                localStorage.setItem(draftKey, JSON.stringify({ savedAt: Date.now(), fields, assistants: data.assistant_ids }));
            } catch { /* Storage may be full or disabled. */ }
        }, 500);
        return () => window.clearTimeout(timer);
    }, [draftKey, draftReady, form.data, template_html]);

    function clearDraft() {
        try { if (draftKey) localStorage.removeItem(draftKey); } catch { /* Storage may be disabled. */ }
    }

    function resetDraft() {
        if (!window.confirm('Hapus rancangan dan kosongkan formulir?')) return;
        clearDraft();
        form.reset();
        form.clearErrors();
        setAssistantSlots([{ key: 0, id: null }, { key: 1, id: null }]);
        setNextAssistantSlot(2);
        if (editorRef.current) editorRef.current.innerHTML = template_html;
        setDraftNotice('Rancangan dihapus.');
    }

    function setAssistantAt(slot: number, id: number | null) {
        const next = assistantSlots.map((currentSlot) => currentSlot.key === slot ? { ...currentSlot, id } : currentSlot);
        setAssistantSlots(next);
        form.setData('assistant_ids', next.flatMap((item) => item.id === null ? [] : [item.id]));
    }

    function changeOperationType(value: string) {
        if (value === 'minor' && requiresMajorOperation(form.data.jenis_operasi)) return;
        form.setData('operasi_type', value);
        if (value === 'major' && selectedDoctor?.position === 'co_asst') form.setData('doctor_id', '');
        const heading = editorRef.current?.querySelector('h1 strong');
        if (heading) {
            heading.textContent = `REKAM MEDIS : ${form.data.jenis_operasi.trim() || '[NAMA JENIS OPERASI]'}`;
            form.setData('medical_result_html', editorRef.current?.innerHTML ?? template_html);
        }
    }

    function changeOperationName(value: string) {
        form.setData('jenis_operasi', value);
        if (requiresMajorOperation(value)) {
            form.setData('operasi_type', 'major');
            if (selectedDoctor?.position === 'co_asst') form.setData('doctor_id', '');
        }
        const heading = editorRef.current?.querySelector('h1 strong');
        if (heading) {
            heading.textContent = `REKAM MEDIS : ${value.trim() || '[NAMA JENIS OPERASI]'}`;
            form.setData('medical_result_html', editorRef.current?.innerHTML ?? template_html);
        }
    }

    function formatResult(command: string, value?: string) {
        editorRef.current?.focus();
        const selection = window.getSelection();
        if (selection && editorSelection.current && editorRef.current?.contains(editorSelection.current.commonAncestorContainer)) {
            selection.removeAllRanges();
            selection.addRange(editorSelection.current);
        }
        document.execCommand(command, false, value);
        form.setData('medical_result_html', editorRef.current?.innerHTML ?? template_html);
    }

    function insertMedicalLink() {
        const value = window.prompt('Masukkan URL tautan (https://):');
        if (value === null) return;
        const href = safeMedicalLink(value.trim());
        if (!href) { window.alert('Gunakan URL HTTP atau HTTPS yang valid.'); return; }
        if (editorSelection.current && !editorSelection.current.collapsed) {
            formatResult('createLink', href);
        } else {
            const link = document.createElement('a');
            link.href = href;
            link.textContent = href;
            formatResult('insertHTML', link.outerHTML);
        }
    }

    function uploadedFiles(files: FileWithPreview[]) {
        return files.flatMap((item) => item.file instanceof File ? [item.file] : []);
    }

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!record && !form.data.ktp_file) {
            form.setError('ktp_file', 'Foto KTP wajib dipilih.');
            return;
        }
        if (isPrivate && !record && form.data.supporting_image_files.length === 0) {
            form.setError('supporting_image_files', 'Foto pendukung wajib minimal satu file.');
            return;
        }
        if (form.data.assistant_ids.length === 0 && !record?.historical_assistants?.length) {
            form.setError('assistant_ids', 'Pilih minimal satu asisten dari hasil pencarian nama.');
            return;
        }
        form.post(record ? (isPrivate ? `/dashboard/forensic/medical-records/${record.id}/update` : `/dashboard/medical-records/${record.id}/update`) : isPrivate ? '/dashboard/forensic/medical-create' : '/dashboard/medical-records', {
            forceFormData: true,
            onSuccess: () => { draftCleared.current = true; clearDraft(); },
        });
    }

    return (
        <>
            <Head title={record ? 'Edit Medical Record' : 'Create Medical Record'} />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <section className="flex flex-wrap items-start justify-between gap-4">
                        <div>
                            <p className="text-muted-foreground text-sm">Medical</p>
                            <h1 className="mt-1 text-2xl font-semibold tracking-tight">{record ? 'Edit Medical Record' : 'Create Medical Record'}</h1>
                            <p className="text-muted-foreground mt-1 text-sm">Complete the patient details, documents, medical report, and assigned team.</p>
                        </div>
                        <Button variant="outline" render={<Link href={isPrivate ? '/dashboard/forensic/medical' : '/dashboard/medical-records'} />}><ArrowLeft /> Kembali ke Rekap</Button>
                    </section>

                    <form onSubmit={submit} className="space-y-5">
                        {draftKey && <div className="flex flex-wrap items-center justify-between gap-2">
                            <p className="text-muted-foreground text-sm" role="status">{draftNotice || 'Rancangan teks disimpan otomatis di perangkat ini selama 7 hari. Lampiran tidak disimpan.'}</p>
                            <Button type="button" variant="outline" size="sm" onClick={resetDraft}>Hapus Rancangan</Button>
                        </div>}
                        <Card>
                            <CardContent className="space-y-4">
                                <div><h2 className="font-semibold">Patient Details</h2><p className="text-muted-foreground text-sm">Patient identity as shown on the document.</p></div>
                                <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                                    <label className={fieldClass}><span>Nama <span className="text-destructive">*</span></span><Input required placeholder="Nama lengkap pasien" value={form.data.patient_name} onChange={(e) => form.setData('patient_name', e.target.value)} />{error('patient_name')}</label>
                                    <label className={fieldClass}><span>Citizen ID <span className="text-destructive">*</span></span><Input required placeholder="Nomor identitas / citizen ID pasien" value={form.data.patient_citizen_id} onChange={(e) => form.setData('patient_citizen_id', e.target.value)} />{error('patient_citizen_id')}</label>
                                    <label className={fieldClass}>Pekerjaan<Input value={form.data.patient_occupation} onChange={(e) => form.setData('patient_occupation', e.target.value)} /></label>
                                    <label className={fieldClass}><span>Tanggal Lahir <span className="text-destructive">*</span></span><Input required type="date" min="1900-01-01" max={todayInJakarta()} value={form.data.patient_dob} onChange={(e) => form.setData('patient_dob', e.target.value)} />{error('patient_dob')}</label>
                                    <label className={fieldClass}>No HP<Input value={form.data.patient_phone} onChange={(e) => form.setData('patient_phone', e.target.value)} /></label>
                                    <label className={fieldClass}><span>Jenis Kelamin <span className="text-destructive">*</span></span><FormSelect required className={nativeSelectClass()} value={form.data.patient_gender} onValueChange={selectedValue => form.setData('patient_gender', selectedValue)}><option value="">Pilih</option><option value="Laki-laki">Laki-laki</option><option value="Perempuan">Perempuan</option></FormSelect>{error('patient_gender')}</label>
                                    <label className={fieldClass}>Alamat<Input value={form.data.patient_address} onChange={(e) => form.setData('patient_address', e.target.value)} /></label>
                                    <label className={fieldClass}>Status<Input placeholder="Opsional" value={form.data.patient_status} onChange={(e) => form.setData('patient_status', e.target.value)} /></label>
                                </div>
                            </CardContent>
                        </Card>

                        <Card>
                            <CardContent className="space-y-4">
                                <div><h2 className="font-semibold">Document Upload</h2><p className="text-muted-foreground text-sm">Select or drag files into the upload area. Supporting photos can be selected together.</p></div>
                                <div className="grid gap-5 lg:grid-cols-2">
                                    <div className="border-border bg-muted/30 space-y-3 rounded-xl border p-4">
                                        <div className="flex items-center justify-between gap-2"><span className="text-sm font-semibold">KTP {!record && <span className="text-destructive">*</span>}</span><span className="text-muted-foreground text-xs">JPG/PNG, maks. 5 MB</span></div>
                                        {record?.ktp_exists && !form.data.ktp_file && <p className="text-muted-foreground text-xs">KTP tersimpan; unggah file baru hanya jika ingin menggantinya.</p>}
                                        <FileUploadCompact maxFiles={1} maxSize={5 * 1024 * 1024} multiple={false} accept="image/png,image/jpeg,image/jpg" buttonLabel="Pilih file / ambil foto" emptyText="Belum ada file KTP" onFilesChange={(files) => form.setData('ktp_file', uploadedFiles(files)[0] ?? null)} />
                                        {error('ktp_file')}
                                    </div>
                                    <div className="border-border bg-muted/30 space-y-3 rounded-xl border p-4">
                                        <div className="flex items-center justify-between gap-2"><span className="text-sm font-semibold">MRI / CT Scan / USG / foto pendukung {isPrivate && !record && <span className="text-destructive">*</span>}</span><span className="text-muted-foreground text-xs">{isPrivate && !record ? 'Wajib · ' : 'Opsional · '}maks. 10 file</span></div>
                                        <FileUploadCompact maxFiles={10} maxSize={5 * 1024 * 1024} multiple accept="image/png,image/jpeg,image/jpg" buttonLabel="Pilih beberapa file" emptyText="Belum ada file pendukung" onFilesChange={(files) => form.setData('supporting_image_files', uploadedFiles(files))} />
                                        {error('supporting_image_files')}
                                    </div>
                                    {isPrivate && <div className="border-border bg-muted/30 space-y-3 rounded-xl border p-4">
                                        <span className="text-sm font-semibold">Surat Permintaan Visum</span>
                                        <FileUploadCompact maxFiles={1} maxSize={5 * 1024 * 1024} multiple={false} accept="image/png,image/jpeg"
                                            buttonLabel="Pilih surat visum" emptyText="Belum ada surat" onFilesChange={files=>form.setData('visum_letter_file',uploadedFiles(files)[0] ?? null)} />
                                        {error('visum_letter_file')}
                                    </div>}
                                </div>
                            </CardContent>
                        </Card>

                        <Card>
                            <CardContent className="space-y-4">
                                <div><h2 className="font-semibold">Medical Report</h2><p className="text-muted-foreground text-sm">Edit the bracketed sections of the standard template to match the examination results.</p></div>
                                <div className="overflow-hidden rounded-xl border shadow-sm">
                                    <div className="bg-muted/40 flex flex-wrap items-center gap-1 border-b p-2">
                                        <Button type="button" variant="outline" size="sm" aria-label="Tebalkan" onClick={() => formatResult('bold')}><strong>B</strong></Button>
                                        <Button type="button" variant="outline" size="sm" aria-label="Miring" onClick={() => formatResult('italic')}><em>I</em></Button>
                                        <Button type="button" variant="outline" size="sm" aria-label="Garis bawah" onClick={() => formatResult('underline')}><span className="underline">U</span></Button>
                                        <Button type="button" variant="outline" size="sm" aria-label="Coret" onClick={() => formatResult('strikeThrough')}><span className="line-through">S</span></Button>
                                        <span className="bg-border mx-1 h-5 w-px" />
                                        <select aria-label="Judul bagian" defaultValue="" className={nativeSelectClass()} onChange={(event) => { if (event.target.value) formatResult('formatBlock', event.target.value); event.target.value = ''; }}>
                                            <option value="">Judul</option><option value="P">Paragraf</option>
                                            {[1, 2, 3, 4, 5, 6].map((level) => <option key={level} value={`H${level}`}>Judul {level}</option>)}
                                        </select>
                                        <Button type="button" variant="outline" size="sm" onClick={() => formatResult('insertUnorderedList')}>• Daftar</Button>
                                        <Button type="button" variant="outline" size="sm" onClick={() => formatResult('insertOrderedList')}>1. Daftar</Button>
                                        <span className="bg-border mx-1 h-5 w-px" />
                                        <Button type="button" variant="outline" size="sm" aria-label="Rata kiri" onClick={() => formatResult('justifyLeft')}>Kiri</Button>
                                        <Button type="button" variant="outline" size="sm" aria-label="Rata tengah" onClick={() => formatResult('justifyCenter')}>Tengah</Button>
                                        <Button type="button" variant="outline" size="sm" aria-label="Rata kanan" onClick={() => formatResult('justifyRight')}>Kanan</Button>
                                        <Button type="button" variant="outline" size="sm" aria-label="Rata kanan kiri" onClick={() => formatResult('justifyFull')}>Rata</Button>
                                        <label className="border-input bg-background flex h-8 cursor-pointer items-center gap-2 rounded-4xl border px-2 text-xs">Warna<input aria-label="Warna teks" type="color" className="size-5 cursor-pointer border-0 bg-transparent p-0" onChange={(event) => formatResult('foreColor', event.target.value)} /></label>
                                        <Button type="button" variant="outline" size="sm" onClick={insertMedicalLink}>Tautan</Button>
                                        <Button type="button" variant="outline" size="sm" onClick={() => formatResult('removeFormat')}>Hapus Format</Button>
                                    </div>
                                    <div
                                        ref={editorRef}
                                        contentEditable
                                        suppressContentEditableWarning
                                        dangerouslySetInnerHTML={{ __html: template_html }}
                                        onInput={(event) => form.setData('medical_result_html', event.currentTarget.innerHTML)}
                                        className="medical-result-editor min-h-[520px] max-h-[70vh] overflow-auto p-6 text-sm leading-7 outline-none focus-visible:ring-2 focus-visible:ring-ring [&_h1]:mb-7 [&_h1]:text-center [&_h1]:text-2xl [&_h1]:font-extrabold [&_h2]:mt-8 [&_h2]:mb-3 [&_h2]:text-lg [&_h2]:font-extrabold [&_ul]:my-3 [&_ul]:list-disc [&_ul]:pl-6 [&_li]:my-1 [&_p]:my-2"
                                    />
                                </div>
                                {error('medical_result_html')}
                            </CardContent>
                        </Card>

                        <Card>
                            <CardContent className="space-y-5">
                                <div><h2 className="font-semibold">Medical Team & Surgery</h2><p className="text-muted-foreground text-sm">Type at least two letters to search for staff, then select a result.</p></div>
                                <div className="grid gap-5 md:grid-cols-2">
                                    <div className="grid gap-2">
                                        <span className="text-sm font-medium">Dokter DPJP <span className="text-destructive">*</span></span>
                                        <StaffPicker
                                            key={form.data.operasi_type}
                                            options={doctorOptions}
                                            placeholder="Ketik nama dokter..."
                                            selectedId={form.data.doctor_id}
                                            onSelect={(id) => form.setData('doctor_id', id === null ? '' : String(id))}
                                        />
                                        <p className="text-muted-foreground text-xs">Co. Asst dapat menjadi DPJP untuk operasi minor.</p>
                                        {error('doctor_id')}
                                    </div>
                                    <fieldset className="grid gap-2">
                                        <legend className="text-sm font-medium">Jenis Operasi <span className="text-destructive">*</span></legend>
                                        <div className="flex flex-wrap gap-3">
                                            <label className={`flex cursor-pointer items-center gap-2 rounded-xl border px-3 py-2 text-sm ${form.data.operasi_type === 'minor' ? 'border-orange-500 bg-orange-50 text-orange-800 dark:bg-orange-950/50 dark:text-orange-200' : 'border-input'}`}><input type="radio" name="operasi_type" value="minor" disabled={requiresMajorOperation(form.data.jenis_operasi)} checked={form.data.operasi_type === 'minor'} onChange={() => changeOperationType('minor')} /> Minor (Kecil)</label>
                                            <label className={`flex cursor-pointer items-center gap-2 rounded-xl border px-3 py-2 text-sm ${form.data.operasi_type === 'major' ? 'border-red-500 bg-red-50 text-red-800 dark:bg-red-950/50 dark:text-red-200' : 'border-input'}`}><input type="radio" name="operasi_type" value="major" checked={form.data.operasi_type === 'major'} onChange={() => changeOperationType('major')} /> Mayor (Besar)</label>
                                        </div>
                                        {requiresMajorOperation(form.data.jenis_operasi) && <p className="text-muted-foreground text-xs">ORIF dikategorikan sebagai operasi mayor.</p>}
                                        {error('operasi_type')}
                                    </fieldset>
                                    <label className={`${fieldClass} md:col-span-2`}>Nama / Jenis Operasi<Input placeholder="Contoh: Open Reduction Internal Fixation (ORIF) Distal Radius-Ulna Sinistra" value={form.data.jenis_operasi} onChange={(e) => changeOperationName(e.target.value)} />{error('jenis_operasi')}</label>
                                </div>

                                <div className="space-y-3">
                                    <div className="flex flex-wrap items-center justify-between gap-2"><div><h3 className="text-sm font-semibold">Asisten Operasi <span className="text-destructive">*</span></h3><p className="text-muted-foreground text-xs">{record?.historical_assistants?.length ? 'Riwayat sumber tetap disimpan saat perubahan.' : 'Minimal satu asisten, minimal jabatan Paramedic.'}</p></div><Button type="button" variant="outline" size="sm" onClick={() => { setAssistantSlots((slots) => [...slots, { key: nextAssistantSlot, id: null }]); setNextAssistantSlot((value) => value + 1); }}><Plus /> Tambah Asisten</Button></div>
                                    {!!record?.historical_assistants?.length && <div className="border-border rounded-xl border p-3 text-sm">
                                        <p className="font-medium">Asisten riwayat sumber</p>
                                        <ol className="mt-1 list-decimal space-y-1 pl-5">{record.historical_assistants.map((name, index) => <li key={index}>{name}</li>)}</ol>
                                    </div>}
                                    <div className="grid gap-3 md:grid-cols-2">
                                        {assistantSlots.map((slot, index) => {
                                            const selectedId = slot.id === null ? '' : String(slot.id);
                                            const excluded = assistantSlots.flatMap((item) => item.id === null || item.id === slot.id ? [] : [item.id]);
                                            return <div key={slot.key} className="flex items-start gap-2 rounded-xl border p-3">
                                                <div className="min-w-0 flex-1 space-y-2"><span className="text-xs font-medium text-muted-foreground">Asisten #{index + 1}</span><StaffPicker options={options.assistants.filter((person) => !excluded.includes(person.id))} placeholder={`Ketik nama asisten ${index + 1}...`} selectedId={selectedId} onSelect={(id) => setAssistantAt(slot.key, id)} /></div>
                                                {assistantSlots.length > 1 && <Button type="button" variant="ghost" size="icon-sm" aria-label={`Hapus asisten ${index + 1}`} onClick={() => { const nextSlots = assistantSlots.filter((current) => current.key !== slot.key); setAssistantSlots(nextSlots); form.setData('assistant_ids', nextSlots.flatMap((item) => item.id === null ? [] : [item.id])); }}><Trash2 className="text-destructive" /></Button>}
                                            </div>;
                                        })}
                                    </div>
                                    {error('assistant_ids')}
                                </div>
                            </CardContent>
                        </Card>
                        <div className="flex justify-end gap-3"><Button type="button" variant="outline" render={<Link href="/dashboard/medical-records" />}>Batal</Button><Button type="submit" disabled={form.processing || options.doctors.length === 0 || (options.assistants.length === 0 && !record?.historical_assistants?.length)}>{form.processing ? 'Menyimpan...' : record ? 'Simpan Perubahan' : 'Simpan Rekam Medis'}</Button></div>
                    </form>
                </main>
            </AppShell>
        </>
    );
}

function StaffPicker({ options, placeholder, selectedId, onSelect }: {
    options: StaffOption[];
    placeholder: string;
    selectedId: string;
    onSelect: (id: number | null) => void;
}) {
    const [query, setQuery] = useState('');
    const matches = query.trim().length < 2 ? [] : options.filter((person) => person.full_name.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())).slice(0, 10);
    return (
        <Autocomplete
            items={matches}
            value={query}
            itemToStringValue={(person) => person.full_name}
            filter={null}
            onValueChange={(value, details) => {
                setQuery(value);
                if (details.reason === 'input-change') onSelect(null);
                if (details.reason === 'item-press') {
                    const person = matches.find((candidate) => candidate.full_name === value);
                    if (person) onSelect(person.id);
                }
            }}
        >
            <div className="relative">
                <AutocompleteInput placeholder={placeholder} autoComplete="off" />
                {query.length >= 2 && <AutocompleteContent>
                    <AutocompleteEmpty>Tidak ada nama yang cocok.</AutocompleteEmpty>
                    <AutocompleteList>
                        {matches.map((person) => <AutocompleteItem key={person.id} value={person} onClick={() => { onSelect(person.id); setQuery(person.full_name); }}>
                            <div className="min-w-0"><div className="truncate font-medium">{person.full_name}</div><div className="text-muted-foreground text-xs">{positionLabels[person.position] ?? person.position}</div></div>
                        </AutocompleteItem>)}
                    </AutocompleteList>
                </AutocompleteContent>}
            </div>
            {selectedId && <p className="text-muted-foreground text-xs">Dipilih: {options.find((person) => String(person.id) === selectedId)?.full_name ?? 'staf medis'}</p>}
        </Autocomplete>
    );
}
