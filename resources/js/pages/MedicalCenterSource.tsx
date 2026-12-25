import { Head, Link } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { StructuredReport } from '@/components/medical/structured-report';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

type Props = {
    code: string;
    patient: string;
    remote: string;
    report: string;
    fields: [string, string | null][];
    patient_fields: [string, string | null][];
    sections: { title: string; fields: [string, string | null][] }[];
};

const labels: Record<string, string> = {
    event: 'Tanggal Tindakan', dob: 'Tanggal Lahir', gender: 'Jenis Kelamin',
    blood: 'Golongan Darah', location: 'Lokasi', operation: 'Operasi',
    diagnosis: 'Diagnosis', anesthesia: 'Anestesi', captured: 'Waktu Pengambilan',
};

export default function MedicalCenterSource({ code, patient, remote, report, fields, patient_fields = [], sections = [] }: Props) {
    return <><Head title={code+' · Medical Center'} /><AppShell>
        <main className="min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
            <header className="flex flex-wrap items-center justify-between gap-3">
                <div><h1 className="text-2xl font-semibold">{code}</h1>
                    <p className="text-muted-foreground text-sm">Medical Center · ID {remote}</p></div>
                <Link className={buttonVariants({variant:'outline'})} href="/dashboard/medical-center-records">Kembali ke daftar</Link>
            </header>
            <Card><CardContent className="space-y-4">
                <h2 className="text-lg font-semibold">{patient}</h2>
                <dl className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                    {[...fields.map(([key,value]) => [labels[key] ?? key,value] as const), ...patient_fields].map(([key,value])=><div key={key}>
                        <dt className="text-muted-foreground text-sm">{key}</dt>
                        <dd className="whitespace-pre-wrap break-words">{value || '—'}</dd>
                    </div>)}
                </dl>
            </CardContent></Card>
            {sections.length ? <StructuredReport fields={sections.flatMap(section => section.fields)} /> : <Card><CardContent className="space-y-3">
                <h2 className="text-lg font-semibold">Laporan Medis</h2>
                {report ? <article className="medical-report-content overflow-x-auto"
                    dangerouslySetInnerHTML={{__html:report}} /> : <p className="text-muted-foreground">Laporan tidak tersedia.</p>}
            </CardContent></Card>}
        </main>
    </AppShell></>;
}
