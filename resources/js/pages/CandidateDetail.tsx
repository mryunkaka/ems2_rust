import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';

type Candidate = {
    id: number; name: string; track: string; status: string; citizen: string | null;
    gender: string | null; age: number | null; phone: string | null; city_duration: string | null;
    schedule: string | null; duty: string | null; experience: string | null; other: string | null;
    ready: string | null; commitment: string | null; motivation: string | null; principle: string | null;
};
type Assessment = { total: number | null; consistency: number | null; focus: number | null; honesty: number | null;
    attitude: number | null; loyalty: number | null; social: number | null; summary: string | null; decision: string | null };
type SourceInterview = {
    reviewer_id: number; reviewer: string; captured_at: string;
    data: {
        questions: {
            question_key: string; question_text: string | null; score: number | string | null;
            question_category?: string | null; criterion_code?: string | null;
            good_answer_guide?: string | null; bad_answer_guide?: string | null;
        }[];
        scores: { criterion_code: string; score: number | string | null; notes: string | null }[];
    };
};
type Props = {
    candidate: Candidate; assessment: Assessment | null;
    detail: { answers: { id: string; question: string | null; answer: string }[]; duration: number | null; risk_flags: string | null } | null;
    documents: { id: string; type: string; url: string; available: boolean; valid: number | null }[];
    source_snapshot: { status: string; ai_decision: string; outcome: string } | null;
    can_interview: boolean;
    can_prepare_detail: boolean;
    source_interviews?: SourceInterview[];
    queue: { status: string; error: string | null } | null;
};

function readAssessmentAudit(raw: string | null | undefined) {
    if (!raw) return null;
    try {
        const audit: unknown = JSON.parse(raw)?.ai_audit;
        if (!audit || typeof audit !== 'object' || Array.isArray(audit)) return null;
        const fields = audit as Record<string, unknown>;
        return {
            realistic: typeof fields.realistic === 'boolean' ? fields.realistic : null,
            penalty: typeof fields.penalty === 'number' ? fields.penalty : null,
            note: typeof fields.note === 'string' ? fields.note : null,
            reviewedAt: typeof fields.reviewed_at === 'string' ? fields.reviewed_at : null,
        };
    } catch {
        return null;
    }
}

export default function CandidateDetail({ candidate: c, assessment: a, detail, documents, source_snapshot: source, source_interviews = [], queue, can_interview, can_prepare_detail }: Props) {
    const page = usePage<{ status?: string }>();
    const { status } = page.props;
    const flags = new URLSearchParams(page.url.split('?')[1]);
    const waiting = queue?.status === 'queued' || queue?.status === 'running';
    const audit = readAssessmentAudit(detail?.risk_flags);
    useEffect(() => {
        if (!waiting) return;
        const timer = window.setInterval(() => router.reload({ only: ['queue', 'assessment', 'detail'] }), 4000);
        return () => window.clearInterval(timer);
    }, [waiting]);
    const back = c.track === 'assistant_manager' ? '/dashboard/assistant-manager-candidates' : '/dashboard/candidates';
    const groups: [string, [string, string | number | null][]][] = [
        ['Identitas Dasar', [['Nama IC', c.name], ['Citizen ID', c.citizen], ['Jenis Kelamin', c.gender],
            ['Umur OOC', c.age], ['Nomor Telepon IC', c.phone], ['Lama di Kota IME', c.city_duration],
            ['Jam Biasanya Online', c.schedule], ['Perkiraan Duty', c.duty]]],
        ['Pengalaman dan Komitmen', [['Pengalaman Medis', c.experience], ['Tanggung Jawab Lain', c.other],
            ['Bersedia Mengikuti Academy / Probation', c.ready], ['Komitmen Aturan', c.commitment]]],
        ['Motivasi', [['Alasan Bergabung', c.motivation], ['Prinsip Kerja', c.principle]]],
    ];
    return <><Head title={'Detail ' + c.name} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3">
            <div><h1 className="text-2xl font-semibold">Candidate Details</h1><p className="text-muted-foreground text-sm">Detail pendaftaran dan hasil assessment.</p></div>
            <Link href={back} className={buttonVariants({variant:'outline'})}>Kembali ke Kandidat</Link>
        </header>
        {status && <p role="status" className="text-muted-foreground text-sm">{status}</p>}
        {!status && !waiting && queue?.status !== 'failed' && <>
            {flags.get('summary_regenerated') === '1' && a?.summary && <p role="status">Ringkasan kandidat tersedia di bagian penilaian.</p>}
            {flags.get('audit_regenerated') === '1' && audit && <p role="status">Hasil audit kandidat tersedia.</p>}
        </>}
        {waiting && <p role="status" className="text-muted-foreground text-sm">Ringkasan sedang diproses.</p>}
        {queue?.status === 'failed' && <p role="alert" className="text-destructive text-sm">{queue.error || 'Pemrosesan AI gagal.'}</p>}
        <Card><CardContent className="flex flex-wrap items-center justify-between gap-3"><div>
            <h2 className="text-xl font-semibold">{c.name}</h2>
            <p className="text-muted-foreground text-sm">Status {source?.status || c.status} · Skor {a?.total ?? '—'} · {source?.ai_decision || a?.decision || '—'}</p>
        </div><Badge variant="secondary">{c.track === 'assistant_manager' ? 'Asisten Manager' : 'Calon Medis'}</Badge></CardContent></Card>
        {!a && <p role="status" className="text-muted-foreground text-sm">Hasil assessment belum tersedia. Formulir dan dokumen tetap dapat dilihat.</p>}
        {groups.map(([title, fields]) => <Card key={title}><CardContent className="space-y-4">
            <h2 className="font-semibold">{title}</h2><dl className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                {fields.map(([label, value]) => <div key={label}><dt className="text-muted-foreground text-sm">{label}</dt>
                    <dd className="whitespace-pre-line break-words">{value || '—'}</dd></div>)}
            </dl></CardContent></Card>)}
        <Card><CardContent className="space-y-3"><h2 className="font-semibold">Dokumen Pelamar</h2>
            {documents.length ? documents.map(d => <div key={d.id} className="flex flex-wrap items-center justify-between gap-2 border-b pb-2">
                <span>{d.type.replaceAll('_',' ').toUpperCase()}</span>{d.available
                    ? <a href={d.url} target="_blank" rel="noreferrer" className="text-primary text-sm underline">{d.url.includes('/account-documents/') ? 'Lihat dokumen akun' : 'Lihat Dokumen'}</a>
                    : <span className="text-muted-foreground text-sm">Berkas belum tersedia</span>}
            </div>) : <p className="text-muted-foreground text-sm">Tidak ada dokumen.</p>}
        </CardContent></Card>
        <Card><CardContent className="space-y-4"><div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="font-semibold">Ringkasan Assessment</h2>
            {can_prepare_detail && a && <Button variant="outline" disabled={waiting} onClick={() => {
                if (window.confirm('Buat ulang ringkasan AI kandidat ini?')) router.post('/dashboard/candidate-details/'+c.id+'/summary');
            }}>Buat Ulang Ringkasan AI</Button>}
        </div>
            {a ? <><div className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6">
                {([['Fokus',a.focus],['Konsistensi',a.consistency],['Sosial',a.social],['Sikap',a.attitude],['Loyalitas',a.loyalty],['Kejujuran',a.honesty]] as const)
                    .map(([label,value]) => <div key={label} className="bg-muted rounded-xl p-3"><p className="text-muted-foreground text-sm">{label}</p><p className="font-semibold">{value ?? '—'}</p></div>)}
            </div><p className="whitespace-pre-line">{a.summary || 'Ringkasan AI belum tersedia.'}</p></>
                : <p className="text-muted-foreground text-sm">Belum ada hasil.</p>}
            {source?.outcome && <p className="text-muted-foreground text-sm">{source.outcome}</p>}
        </CardContent></Card>
        {detail && <Card><CardContent className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <h2 className="font-semibold">Assessment Audit</h2>
                {can_prepare_detail && <Button variant="outline" disabled={waiting} onClick={() => {
                    if (!audit || window.confirm('Jalankan ulang audit AI? Hasil lama dipertahankan jika proses gagal.'))
                        router.post('/dashboard/candidate-details/' + c.id + '/audit');
                }}>{audit ? 'Audit Ulang dengan AI' : 'Buat Audit AI'}</Button>}
            </div>
            {audit ? <>
                {audit.realistic !== null && <p>{audit.realistic ? 'Pola jawaban dinilai realistis' : 'Pola jawaban perlu ditinjau ulang'}</p>}
                {audit.penalty !== null && <p className="text-muted-foreground text-sm">Koreksi tercatat · {audit.penalty} poin</p>}
                {audit.note && <p className="whitespace-pre-wrap text-sm">{audit.note}</p>}
                {audit.reviewedAt && <p className="text-muted-foreground text-xs">{audit.reviewedAt}</p>}
            </> : <p className="text-muted-foreground text-sm">Audit belum tersedia.</p>}
        </CardContent></Card>}
        {detail && <Card><CardContent className="space-y-3"><h2 className="font-semibold">Jawaban Kandidat</h2>
            <p className="text-muted-foreground text-sm">Durasi {detail.duration ?? '—'} detik</p>
            <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow><TableHead className="p-2">No.</TableHead><TableHead className="p-2">Pertanyaan</TableHead><TableHead className="p-2">Jawaban</TableHead></TableRow></TableHeader>
                <TableBody>{detail.answers.map((answer,i) => <TableRow key={answer.id} className="border-t"><TableCell className="p-2">{i+1}</TableCell>
                    <TableCell className="p-2">{answer.question || 'Pertanyaan tidak tersedia'}</TableCell><TableCell className="p-2">{answer.answer}</TableCell></TableRow>)}</TableBody></Table></div>
        </CardContent></Card>}
        {source_interviews.map(interview => <Card key={interview.reviewer_id}><CardContent className="space-y-4">
            <div><h2 className="font-semibold">Riwayat Interview EMS2</h2>
                <p className="text-muted-foreground text-sm">{interview.reviewer} · Baca saja · {interview.captured_at}</p></div>
            <details className="rounded-lg border p-3"><summary className="cursor-pointer font-medium">
                Pertanyaan sumber ({interview.data.questions.length})</summary>
                <div className="mt-3 space-y-3">{interview.data.questions.map(question => <div key={question.question_key} className="border-t pt-2">
                    <p>{question.question_text || question.question_key}</p>
                    <p className="text-muted-foreground text-sm">Nilai {question.score ?? '—'}</p>
                    {(question.question_category || question.criterion_code) && <p className="text-muted-foreground text-sm">
                        {[question.question_category, question.criterion_code].filter(Boolean).join(' · ')}
                    </p>}
                    {(question.good_answer_guide || question.bad_answer_guide) && <details className="mt-2 text-sm">
                        <summary className="cursor-pointer font-medium">Panduan jawaban</summary>
                        {question.good_answer_guide && <p className="mt-2 whitespace-pre-wrap break-words"><strong>Jawaban baik</strong> · {question.good_answer_guide}</p>}
                        {question.bad_answer_guide && <p className="mt-2 whitespace-pre-wrap break-words"><strong>Jawaban kurang baik</strong> · {question.bad_answer_guide}</p>}
                    </details>}
                </div>)}</div>
            </details>
            <details className="rounded-lg border p-3"><summary className="cursor-pointer font-medium">
                Penilaian sumber ({interview.data.scores.length})</summary>
                <div className="mt-3 space-y-3">{interview.data.scores.map(score => <div key={score.criterion_code} className="border-t pt-2">
                    <p>{score.criterion_code} · {score.score ?? '—'}</p>
                    {score.notes && <p className="whitespace-pre-wrap text-sm">{score.notes}</p>}
                </div>)}</div>
            </details>
        </CardContent></Card>)}
        {can_interview && c.status === 'interview' && <Link className={buttonVariants()} href={'/dashboard/candidate-interviews/'+c.id}>Buka Interview</Link>}
        {['final_review','accepted','rejected'].includes(c.status) && <Link className={buttonVariants({variant:'outline'})} href={'/dashboard/candidate-decisions/'+c.id}>Lihat Keputusan</Link>}
    </main></AppShell></>;
}
