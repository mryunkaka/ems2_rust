import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, FileText, Pencil, Trash2, TriangleAlert } from 'lucide-react';

import { AppShell } from '@/components/app-shell/app-shell';
import { StructuredReport } from '@/components/medical/structured-report';
import { Alert, AlertDescription, AlertTitle } from '@/components/reui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { TooltipProvider } from '@/components/ui/tooltip';

type MedicalRecord = {
    id: number;
    record_code: string;
    patient_name: string;
    patient_citizen_id: string | null;
    patient_occupation: string | null;
    patient_dob: string | null;
    patient_phone: string | null;
    patient_gender: string | null;
    patient_blood_type: string | null;
    patient_address: string | null;
    patient_status: string | null;
    operation_type: string;
    operation_name: string | null;
    doctor_name: string | null;
    assistant_names: string[];
    dump_assistant_history: string[];
    creator_name: string | null;
    medical_result_html: string;
    clinical_sections: { title: string; fields: [string, string | null][] }[];
    supplementary_clinical_sections: { title: string; fields: [string, string | null][] }[];
    documents: { label: string; kind: string; index: number; available: boolean }[];
    source: { id: number; unit: string; sections: [string, string][]; matches_local_report: boolean; matches_legacy_fields: boolean; differences: { label: string; local: string; source: string }[] } | null;
    created_at: string | null;
};

type PrivateRecordLog = { action: string; actor: string | null; notes: string | null; date: string };
const privateActionLabels: Record<string, string> = { created: 'Dibuat', viewed: 'Dilihat', edited: 'Diedit', deleted: 'Dihapus' };
const privateConflictLabels: Record<string, string> = { _team: 'tim medis', _attachments: 'dokumen', identity: 'identitas' };

export default function MedicalRecordPage({ record, private: isPrivate = false, history = [], can_modify = false, private_conflicts = [] }: { record: MedicalRecord; private?: boolean; history?: PrivateRecordLog[]; can_modify?: boolean; private_conflicts?: string[] }) {
    const documentBase = isPrivate ? '/dashboard/forensic/medical' : '/dashboard/medical-records';
    return (
        <>
            <Head title={`Medical Record ${record.record_code}`} />
            <TooltipProvider>
                <AppShell>
                    <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                        <div className="flex flex-wrap items-start justify-between gap-4">
                            <div>
                                <p className="text-muted-foreground flex items-center gap-2 text-sm"><FileText className="size-4" /> Medical Record</p>
                                <h1 className="mt-1 text-2xl font-semibold tracking-tight">{record.record_code}</h1>
                                <p className="text-muted-foreground mt-1 text-sm">Created {record.created_at || '—'}</p>
                            </div>
                            <div className="flex flex-wrap gap-2">
                                {can_modify && !isPrivate && <Button variant="outline" className="text-destructive" onClick={() => {
                                    if (window.confirm(`Hapus rekam medis ${record.record_code} milik ${record.patient_name}?`)) {
                                        router.post(`/dashboard/medical-records/${record.id}/delete`);
                                    }
                                }}><Trash2 className="size-4" /> Hapus</Button>}
                                {can_modify && <Button render={<Link href={isPrivate ? `/dashboard/forensic/medical-records/${record.id}/edit` : `/dashboard/medical-records/${record.id}/edit`} />}><Pencil className="size-4" /> Edit</Button>}
                                <Button variant="outline" render={<Link href={isPrivate ? '/dashboard/forensic/medical' : '/dashboard/medical-records'} />}><ArrowLeft className="size-4" /> {isPrivate ? 'Back to Private Medical Records' : 'Back to Medical Records'}</Button>
                            </div>
                        </div>

                        {isPrivate && private_conflicts.length > 0 && (
                            <Alert variant="warning">
                                <TriangleAlert />
                                <AlertTitle>Source changes require review</AlertTitle>
                                <AlertDescription>
                                    Data lokal dipertahankan. Periksa perbedaan pada {private_conflicts.map((field) => privateConflictLabels[field] ?? field.replaceAll('_', ' ')).join(', ')}.
                                </AlertDescription>
                            </Alert>
                        )}

                        <Card>
                            <CardContent className="space-y-5 p-5 sm:p-7">
                                <section className="border-b pb-5">
                                    <div className="flex flex-wrap items-center justify-between gap-3">
                                        <div><p className="text-muted-foreground text-sm">Patient</p><h2 className="mt-1 text-xl font-semibold">{record.patient_name}</h2></div>
                                        <Badge variant="outline" className={record.operation_type === 'Mayor' ? 'border-red-200 bg-red-100 text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200' : 'border-orange-200 bg-orange-100 text-orange-800 dark:border-orange-800 dark:bg-orange-950 dark:text-orange-200'}>{record.operation_type}</Badge>
                                    </div>
                                    <div className="mt-5 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                                        <Field label="Citizen ID" value={record.patient_citizen_id} />
                                        <Field label="Occupation" value={record.patient_occupation} />
                                        <Field label="Date of Birth" value={record.patient_dob} />
                                        <Field label="Phone" value={record.patient_phone} />
                                        <Field label="Gender" value={translateGender(record.patient_gender)} />
                                        <Field label="Blood Type" value={record.patient_blood_type} />
                                        <Field label="Address" value={record.patient_address} />
                                        <Field label="Patient Status" value={record.patient_status} />
                                    </div>
                                </section>
                                <section className="border-b pb-5">
                                    <h2 className="font-semibold">Medical Team</h2>
                                    <div className="mt-3 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                                        <Field label="Attending Physician" value={record.doctor_name} />
                                        <div>
                                            <p className="text-muted-foreground text-sm">Assistants</p>
                                            {record.assistant_names.length ? <ol className="mt-1 list-decimal space-y-1 pl-5">{record.assistant_names.map((name, index) => <li key={`${name}-${index}`}>{name}</li>)}</ol> : <p className="mt-1">—</p>}
                                        </div>
                                        <Field label="Recorded By" value={record.creator_name} />
                                    </div>
                                    <Field label="Procedure" value={record.operation_name} />
                                    {!!record.dump_assistant_history?.length && (
                                        <details className="mt-4 rounded-xl border p-4">
                                            <summary className="cursor-pointer font-medium">Asisten pada arsip SQL awal</summary>
                                            <p className="text-muted-foreground mt-2 text-sm">Riwayat dari arsip awal, terpisah dari tim medis aktif.</p>
                                            <ol className="mt-2 list-decimal space-y-1 pl-5">{record.dump_assistant_history.map((name, index) => <li key={index}>{name}</li>)}</ol>
                                        </details>
                                    )}
                                </section>
                                {record.source && (
                                    <section className="border-b pb-5">
                                        <h2 className="font-semibold">Source Record</h2>
                                        <p className="text-muted-foreground mt-1 text-sm">Snapshot EMS2 tersedia untuk membandingkan laporan dan riwayat sumber.</p>
                                        <Button variant="outline" className="mt-3" render={<Link href={`/dashboard/medical-records/source/${record.source.id}?unit=${record.source.unit}`} />}>Lihat Snapshot EMS2</Button>
                                        {record.source.differences.length > 0 && (
                                            <details className="mt-4 rounded-xl border p-4">
                                                <summary className="cursor-pointer font-medium">Perbedaan bidang klinis ({record.source.differences.length})</summary>
                                                <p className="text-muted-foreground mt-2 text-sm">Catatan lokal dipertahankan. Tinjau perbedaan dengan snapshot EMS2.</p>
                                                <div className="mt-3 grid gap-3">
                                                    {record.source.differences.map((difference) => (
                                                        <div key={difference.label} className="rounded-lg border p-3">
                                                            <p className="font-medium">{difference.label}</p>
                                                            <div className="mt-2 grid gap-3 sm:grid-cols-2">
                                                                <div><p className="text-muted-foreground text-sm">Lokal</p><p className="whitespace-pre-wrap break-words">{difference.local || '—'}</p></div>
                                                                <div><p className="text-muted-foreground text-sm">EMS2</p><p className="whitespace-pre-wrap break-words">{difference.source || '—'}</p></div>
                                                            </div>
                                                        </div>
                                                    ))}
                                                </div>
                                            </details>
                                        )}
                                        {record.source.sections.length > 0 && !record.source.matches_local_report && !record.source.matches_legacy_fields && (
                                            <details className="mt-4 rounded-xl border p-4">
                                                <summary className="cursor-pointer font-medium">Laporan Terstruktur EMS2 (snapshot)</summary>
                                                <StructuredReport fields={record.source.sections} />
                                            </details>
                                        )}
                                    </section>
                                )}
                                {record.documents.length > 0 && (
                                    <section className="border-b pb-5">
                                        <h2 className="font-semibold">Documents</h2>
                                        <div className="mt-3 flex flex-wrap gap-2">
                                            {record.documents.map((doc) => doc.available ? (
                                                <Button key={`${doc.kind}-${doc.index}`} variant="outline"
                                                    render={<a href={`${documentBase}/${record.id}/documents/${doc.kind}/${doc.index}`} target="_blank" rel="noreferrer" />}>
                                                    <FileText className="size-4" /> {doc.label}
                                                </Button>
                                            ) : (
                                                <Button key={`${doc.kind}-${doc.index}`} variant="outline" disabled>
                                                    <FileText className="size-4" /> {doc.label} · Berkas belum tersedia
                                                </Button>
                                            ))}
                                        </div>
                                    </section>
                                )}
                                <section>
                                    <h2 className="mb-4 font-semibold">Full Medical Report</h2>
                                    {record.clinical_sections.some(section => section.fields.some(([, value]) => value?.trim())) ? (
                                        <StructuredReport fields={record.clinical_sections.flatMap(section => section.fields)} />
                                    ) : record.source?.matches_local_report || record.source?.matches_legacy_fields ? (
                                        <>
                                            <StructuredReport fields={record.source.sections} />
                                            {record.source.matches_legacy_fields && <details className="mt-4 rounded-xl border p-4">
                                                <summary className="cursor-pointer font-medium">Laporan Lokal Lengkap</summary>
                                                <article className="medical-report-content mt-4 overflow-x-auto" dangerouslySetInnerHTML={{ __html: record.medical_result_html }} />
                                            </details>}
                                        </>
                                    ) : record.medical_result_html.trim() ? (
                                        <article className="medical-report-content overflow-x-auto rounded-lg border bg-card p-5 text-foreground sm:p-8 [&_h1]:mb-4 [&_h1]:text-center [&_h1]:text-2xl [&_h2]:mt-7 [&_h2]:mb-3 [&_h2]:text-lg [&_p]:my-3 [&_ul]:my-3 [&_ul]:list-disc [&_ol]:my-3 [&_ol]:list-decimal [&_li]:ml-6" dangerouslySetInnerHTML={{ __html: record.medical_result_html }} />
                                    ) : (
                                        <p className="text-muted-foreground rounded-lg border p-6 text-center">No medical report content was saved for this record.</p>
                                    )}
                                    {record.supplementary_clinical_sections?.some(section => section.fields.some(([, value]) => value?.trim())) && (
                                        <details className="mt-4 rounded-xl border p-4">
                                            <summary className="cursor-pointer font-medium">Bidang klinis tersimpan</summary>
                                            <p className="text-muted-foreground mt-2 text-sm">Bidang terstruktur disimpan terpisah dari laporan lokal di atas.</p>
                                            <StructuredReport fields={record.supplementary_clinical_sections.flatMap(section => section.fields)} />
                                        </details>
                                    )}
                                </section>
                                {isPrivate && history.length > 0 && (
                                    <section className="border-t pt-5">
                                        <h2 className="font-semibold">Activity History</h2>
                                        <ul className="mt-3 space-y-2">
                                            {history.map((entry, index) => (
                                                <li key={index} className="rounded-lg border p-3 text-sm">
                                                    <p className="font-medium">{privateActionLabels[entry.action] ?? entry.action}</p>
                                                    <p className="text-muted-foreground">{entry.actor ?? '—'} · {entry.date}</p>
                                                    {entry.notes && <p>{entry.notes}</p>}
                                                </li>
                                            ))}
                                        </ul>
                                    </section>
                                )}
                            </CardContent>
                        </Card>
                    </main>
                </AppShell>
            </TooltipProvider>
        </>
    );
}

function translateGender(value: string | null) {
    if (value === 'Laki-laki') return 'Male';
    if (value === 'Perempuan') return 'Female';
    return value;
}

function Field({ label, value, multiline = false }: { label: string; value: string | null; multiline?: boolean }) {
    return (
        <div className={multiline ? 'border-b pb-4 last:border-b-0' : ''}>
            <p className="text-muted-foreground text-sm">{label}</p>
            <p className="mt-1 whitespace-pre-wrap">{value?.trim() || '—'}</p>
        </div>
    );
}
