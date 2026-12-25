import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';

import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Input } from '@/components/ui/input';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Textarea } from '@/components/ui/textarea';

type Question = { text: string; category: string; criterion_code: string; intent: string; good_answer: string; bad_answer: string };
type Pack = { medical_questions: Question[]; personal_questions: Question[] };
type Criterion = { id: number; code: string; label: string; weight: number; score: number | null };
type Candidate = { id: number; name: string; track: string; status: string; experience: string | null; motivation: string | null;
    principle: string | null; schedule: string | null; duty: string | null; academy: string | null; commitment: string | null;
    citizen: string | null; gender: string | null; age: number | null; phone: string | null; city_duration: string | null; other: string | null; ready: string | null };
type AssessmentDetail = { answers: { id: string; question: string | null; answer: string }[]; duration: number | null; risk_flags: string | null };
type Document = { id: string; url: string; type: string; valid: number | null; notes: string | null; available: boolean };
type Reviewer = { id: number; name: string; score: string | null; criteria_count: number; notes: string | null };
type Assessment = { total: number | null; consistency: number | null; focus: number | null; honesty: number | null;
    attitude: number | null; loyalty: number | null; social: number | null; summary: string | null; decision: string | null };
type DecisionSummary = { test: number; interview: number; confidence: number; grade: string; reviewers: number; combined: number; recommendation: string; preview: boolean; flags: Record<string, unknown> };
type Decision = { result: string; reason: string | null; linked: boolean; system_result: string; overridden: boolean;
    role: string | null; division: string | null; position: string | null; batch: number | null; decided_by: string; decided_at: string | null };
type SourceSnapshot = { status: string; ai_decision: string; outcome: string; captured_at: string };
type Props = { assessment: Assessment | null; notes: string | null; result: { average: string; grade: string; notes: string | null } | null; candidate: Candidate; pack: Pack | null; responses: Record<string, number>; criteria: Criterion[];
    queue: { status: string; error: string | null } | null; summary: number; locked: boolean; can_finish: boolean; can_manage_sessions: boolean;
    decision_summary: DecisionSummary | null; decision: Decision | null; detail: AssessmentDetail | null; documents: Document[]; reviewers: Reviewer[]; source_snapshot: SourceSnapshot | null; decision_only: boolean };

function assessmentAudit(raw: string | null) {
    if (!raw) return null;
    try {
        const parsed = JSON.parse(raw) as Record<string, unknown> | null;
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
        const audit = parsed.ai_audit;
        if (!audit || typeof audit !== 'object' || Array.isArray(audit)) return null;
        const fields = audit as Record<string, unknown>;
        return {
            realistic: typeof fields.realistic === 'boolean' ? fields.realistic : null,
            penalty: typeof fields.penalty === 'number' ? fields.penalty : null,
            note: typeof fields.note === 'string' ? fields.note : null,
            model: typeof fields.model === 'string' ? fields.model : null,
            reviewedAt: typeof fields.reviewed_at === 'string' ? fields.reviewed_at : null,
        };
    } catch {
        return null;
    }
}

export default function CandidateInterview({ candidate, assessment, detail, documents, reviewers, notes: savedNotes, result, pack, responses, queue, summary, locked, can_finish, can_manage_sessions, decision_summary, decision, source_snapshot, decision_only }: Props) {
    const { status } = usePage<{ status?: string }>().props;
    const [questionScores, setQuestionScores] = useState<number[]>(() => Array.from({ length: 20 }, (_, i) =>
        responses[`${i < 10 ? 'medical' : 'personal'}_${i % 10 + 1}`] ?? 0));
    const [notes, setNotes] = useState(savedNotes ?? '');
    const [errors, setErrors] = useState<Record<string, string>>({});
    const [busy, setBusy] = useState(false);
    const [finalResult, setFinalResult] = useState(decision_summary?.recommendation ?? 'tidak_lolos');
    const [overrideDecision, setOverrideDecision] = useState(false);
    const [position, setPosition] = useState('trainee');
    const [division, setDivision] = useState('General Affair');
    const [role, setRole] = useState('Probation Manager');
    const [batch, setBatch] = useState('1');
    const [pin, setPin] = useState('');
    const [reason, setReason] = useState('');
    const [resetOpen, setResetOpen] = useState(false);
    const [resetReason, setResetReason] = useState('');
    const [removing, setRemoving] = useState<Reviewer | null>(null);
    const base = `/dashboard/candidate-interviews/${candidate.id}`;
    const waiting = queue?.status === 'queued' || queue?.status === 'running';
    useEffect(() => {
        if (!waiting) return;
        const timer = window.setInterval(() => router.reload({ only: ['pack', 'queue', 'responses', 'criteria', 'notes', 'summary', 'result', 'decision_summary', 'reviewers', 'assessment'] }), 4000);
        return () => window.clearInterval(timer);
    }, [waiting]);
    useEffect(() => {
        setQuestionScores(Array.from({ length: 20 }, (_, i) =>
            responses[`${i < 10 ? 'medical' : 'personal'}_${i % 10 + 1}`] ?? 0));
    }, [candidate.id, responses]);
    useEffect(() => { setNotes(savedNotes ?? ''); }, [candidate.id, savedNotes]);
    useEffect(() => {
        if (decision_summary && !decision_summary.preview) setFinalResult(decision_summary.recommendation);
    }, [candidate.id, decision_summary?.preview, decision_summary?.recommendation]);
    useEffect(() => {
        setOverrideDecision(false);
        setReason('');
    }, [candidate.id]);
    const chosenResult = decision_only && decision_summary
        ? overrideDecision
            ? decision_summary.recommendation === 'lolos' ? 'tidak_lolos' : 'lolos'
            : decision_summary.recommendation
        : finalResult;
    function post(path: string, data: Record<string, string | number | number[]> = {}) {
        setBusy(true);
        router.post(base + path, data, { preserveScroll: true,
            onError: e => setErrors(e as Record<string, string>), onSuccess: () => setErrors({}), onFinish: () => setBusy(false) });
    }
    const questions = pack ? [...pack.medical_questions, ...pack.personal_questions] : [];
    const audit = assessmentAudit(detail?.risk_flags ?? null);
    const interviewStage = candidate.status === 'interview' || candidate.status === 'ai_completed';
    const editable = interviewStage && !locked && !waiting;
    return <><Head title={decision_only ? 'Candidate Decision' : 'Candidate Interview'} /><AppShell><main className="space-y-5 p-3 sm:p-4 lg:p-6">
        <header><Link className="text-primary text-sm" href={candidate.track === 'assistant_manager' ? '/dashboard/assistant-manager-candidates' : '/dashboard/candidates'}>← Back to Candidates</Link>
            <h1 className="text-2xl font-semibold">{decision_only ? 'Candidate Decision' : 'Candidate Interview'}</h1><p className="text-muted-foreground text-sm">{candidate.name} · {candidate.status}</p></header>
        {status && <p role="status" className="text-sm">{status}</p>}
        {source_snapshot && <Card><CardContent className="space-y-2 py-5">
            <h2 className="font-semibold">Snapshot EMS2</h2>
            <p className="text-muted-foreground text-sm">Data ekspor sumber per {source_snapshot.captured_at}. Perubahan kandidat di Rust menonaktifkan snapshot ini.</p>
            <p>Status sumber · {source_snapshot.status}</p>
            <p>Rekomendasi AI sumber · {source_snapshot.ai_decision}</p>
            <p className="whitespace-pre-wrap">Hasil / Interviewer sumber · {source_snapshot.outcome}</p>
        </CardContent></Card>}
        <Card><div className="px-6 pt-5"><h2 className="font-semibold">Candidate Profile</h2></div>
            <CardContent className="grid gap-4 sm:grid-cols-2">{[
                ['Citizen ID', candidate.citizen], ['Jenis Kelamin', candidate.gender], ['Umur OOC', candidate.age],
                ['Telepon IC', candidate.phone], ['Lama di Kota', candidate.city_duration], ['Tanggung Jawab Lain', candidate.other],
                ['Bersedia Probation', candidate.ready],
                ['Pengalaman', candidate.experience], ['Motivasi', candidate.motivation], ['Prinsip Kerja', candidate.principle],
                ['Jadwal Online', candidate.schedule], ['Durasi Duty', candidate.duty], ['Kesiapan Akademi', candidate.academy],
                ['Komitmen Aturan', candidate.commitment],
            ].map(([label, value]) => <div key={label}><p className="text-muted-foreground text-sm">{label}</p><p className="whitespace-pre-wrap">{value || '—'}</p></div>)}</CardContent></Card>
        {assessment && <Card><div className="px-6 pt-5"><h2 className="font-semibold">AI Test Results</h2></div>
            <CardContent className="grid gap-3 sm:grid-cols-3">{[
                ['Total', assessment.total],
                ...(decision_only ? [] : [
                    ['Konsistensi', assessment.consistency], ['Fokus', assessment.focus],
                    ['Kejujuran', assessment.honesty], ['Sikap', assessment.attitude], ['Loyalitas', assessment.loyalty],
                    ['Sosial', assessment.social],
                ]),
                ['Rekomendasi', assessment.decision],
            ].map(([label, value]) => <div key={label}><p className="text-muted-foreground text-sm">{label}</p><p>{value ?? '—'}</p></div>)}
                <div className="space-y-2 sm:col-span-3">
                    <h3 className="font-medium">Ringkasan AI</h3>
                    <p className="whitespace-pre-wrap">{assessment.summary || 'Ringkasan AI belum tersedia untuk kandidat ini.'}</p>
                    {!decision_only && !assessment.summary && interviewStage && !locked &&
                        <Button type="button" variant="outline" disabled={busy || waiting} onClick={() => post('/summary')}>Buat Ringkasan AI</Button>}
                    <p className="text-muted-foreground text-xs">Ringkasan menjadi konteks interviewer. Keputusan akhir tetap ditinjau pengelola.</p>
                </div>
            </CardContent></Card>}
        {documents.length > 0 && <Card><CardContent className="space-y-3 py-5"><h2 className="font-semibold">Applicant Documents</h2>
            {documents.map(d => <div key={d.id} className="flex flex-wrap items-center justify-between gap-2 border-b pb-2">
                <div><p>{d.type.replaceAll('_', ' ').toUpperCase()}</p><p className="text-muted-foreground text-sm">{d.notes}</p></div>
                {d.available ? <a className="text-primary text-sm underline" href={d.url} target="_blank" rel="noreferrer">{d.url.includes('/account-documents/') ? 'Lihat dokumen akun' : 'Buka dokumen'}</a>
                    : <span className="text-muted-foreground text-sm">Berkas belum tersedia lokal</span>}
            </div>)}
        </CardContent></Card>}
        {detail && <Card><CardContent className="space-y-3 py-5"><h2 className="font-semibold">Assessment Answers</h2>
            <p className="text-muted-foreground text-sm">Durasi · {detail.duration == null ? '—' : `${Math.floor(detail.duration / 60)} menit ${detail.duration % 60} detik`} ·
                Ya {detail.answers.filter(a => a.answer.toLowerCase() === 'ya').length} · Tidak {detail.answers.filter(a => a.answer.toLowerCase() === 'tidak').length}</p>
            <div className="space-y-2 rounded-lg border p-3">
                <h3 className="font-medium">Audit Kewajaran Skor (AI)</h3>
                {audit && audit.realistic !== null && <p className={audit.realistic ? 'text-emerald-700 dark:text-emerald-400' : 'text-amber-700 dark:text-amber-400'}>
                    {audit.realistic ? 'Pola jawaban dinilai realistis' : 'Pola jawaban perlu ditinjau ulang'}
                </p>}
                {audit?.penalty != null && audit.penalty > 0 && <p>Koreksi skor tercatat · −{audit.penalty} poin</p>}
                {audit?.note && <p className="whitespace-pre-wrap text-sm">{audit.note}</p>}
                {(audit?.model || audit?.reviewedAt) && <p className="text-muted-foreground text-xs">{[audit.model && `Model: ${audit.model}`, audit.reviewedAt && `Diaudit: ${audit.reviewedAt}`].filter(Boolean).join(' · ')}</p>}
                {!decision_only && interviewStage && !locked && <Button type="button" variant="outline" disabled={busy || waiting} onClick={() => {
                    if (!audit || window.confirm('Jalankan ulang audit AI? Hasil lama dipertahankan jika proses gagal.')) post('/audit');
                }}>{audit ? 'Audit Ulang dengan AI' : 'Buat Audit AI'}</Button>}
                <p className="text-muted-foreground text-xs">Hasil audit tersimpan untuk ditinjau petugas.</p>
            </div>
            {detail.risk_flags && <details className="text-muted-foreground text-sm"><summary className="cursor-pointer">Data audit tersimpan</summary>
                <pre className="mt-2 whitespace-pre-wrap break-all">{detail.risk_flags}</pre>
            </details>}
            <details><summary className="cursor-pointer text-sm font-medium">Lihat jawaban kandidat</summary>
                <ol className="mt-3 list-decimal space-y-2 pl-5 text-sm">{detail.answers.map(a => <li key={a.id}>
                    {a.question ?? `Pertanyaan #${a.id}`} · <strong>{a.answer}</strong>
                </li>)}</ol>
            </details>
        </CardContent></Card>}
        {!decision_only && <><Card><div className="px-6 pt-5"><h2 className="font-semibold">Interview Questions</h2>
            <p className="text-muted-foreground text-sm">{summary} interviewer telah menyimpan penilaian.</p></div>
            <CardContent className="space-y-4">
                {waiting && <p role="status" className="text-muted-foreground text-sm">Menyiapkan pertanyaan interview…</p>}
                {queue?.status === 'failed' && <p role="alert" className="text-destructive text-sm">{queue.error}</p>}
                {pack && editable && <Button type="button" variant="outline" disabled={busy}
                    onClick={() => { if (window.confirm('Generate ulang akan mengganti pertanyaan dan menghapus nilai Anda untuk kandidat ini setelah pertanyaan baru berhasil dibuat. Lanjutkan?')) post('/regenerate'); }}>
                    Generate Ulang Pertanyaan
                </Button>}
                {!pack && <div className="space-y-2">
                    {editable && <Button disabled={busy || waiting} onClick={() => post('/prepare')}>Siapkan Pertanyaan AI</Button>}
                    {!editable && <p className="text-muted-foreground text-sm">Pertanyaan untuk akun ini belum tersedia.</p>}
                </div>}
                {pack && questions.map((q, i) => <div key={i} className="space-y-2 border-b pb-4">
                    <p className="text-muted-foreground text-xs">{i < 10 ? 'Medis / SOP' : 'Kepribadian'} · {i % 10 + 1}</p>
                    <p className="font-medium">{q.text}</p>
                    <details className="text-muted-foreground text-sm"><summary className="cursor-pointer">Panduan jawaban</summary>
                        <p className="mt-1">Baik · {q.good_answer}</p><p>Kurang · {q.bad_answer}</p></details>
                    <Label htmlFor={`question-${i}`}>Nilai jawaban</Label>
                    <FormSelect id={`question-${i}`} className={nativeSelectClass()} value={questionScores[i]} disabled={!editable}
                        onValueChange={selectedValue => setQuestionScores(old => old.map((v,j) => j === i ? Number(selectedValue) : v))}>
                        <option value={0}>Pilih nilai</option>{[1,2,3,4,5].map(n => <option key={n} value={n}>{n}</option>)}
                    </FormSelect>
                </div>)}
                {pack && <><p className="text-muted-foreground text-sm">Nilai parsial dapat disimpan. Nilai kriteria dihitung dari jawaban yang dinilai.</p>
                    <Label htmlFor="notes">Catatan Interview</Label><Textarea id="notes" value={notes} disabled={!editable} onChange={e => setNotes(e.target.value)} />
                    {editable && <Button disabled={busy || questionScores.every(n => !n)}
                        onClick={() => post('/scores', { question_scores: questionScores, notes })}>Simpan Penilaian</Button>}
                </>}
            </CardContent></Card>
        {can_finish && editable && <Card><div className="px-6 pt-5"><h2 className="font-semibold">Finalize Interview</h2></div>
            <CardContent className="space-y-3">
                <p className="text-muted-foreground text-sm">Skor dan grade dihitung otomatis dari nilai berbobot serta konsistensi antarinterviewer.</p>
                <Button disabled={busy || summary < 2} onClick={() => { if (window.confirm('Selesaikan dan kunci penilaian interview?')) post('/finish', {}); }}>Selesaikan Interview</Button>
                {summary < 2 && <p className="text-muted-foreground text-sm">Diperlukan minimal dua interviewer.</p>}
            </CardContent></Card>}</>}
        {result && <Card><CardContent className="space-y-2 py-5"><h2 className="font-semibold">Interview Result</h2>
            <p>{locked ? 'Penilaian telah dikunci.' : 'Pratinjau penilaian.'} Grade · {result.grade} · Skor {result.average}</p><p>{result.notes}</p>
        </CardContent></Card>}
        {decision_only && <Card><CardContent className="space-y-3 py-5">
            <h2 className="font-semibold">Interviewer yang Sudah Menilai</h2>
            {reviewers.length === 0 && <p className="text-muted-foreground text-sm">Belum ada HR yang mengisi penilaian.</p>}
            {reviewers.map(r => <div key={r.id} className="space-y-1 rounded-lg border p-3">
                <p className="font-medium">{r.name}</p>
                <p className="text-muted-foreground text-sm">Mengisi {r.criteria_count} penilaian · Skor {r.score ?? '—'}</p>
                <p className="whitespace-pre-wrap text-sm">Catatan: {r.notes || 'Belum menulis catatan.'}</p>
            </div>)}
        </CardContent></Card>}
        {!decision_only && (can_finish || can_manage_sessions) && reviewers.length > 0 && <Card><CardContent className="space-y-3 py-5">
            <h2 className="font-semibold">Interviewers</h2>
            {reviewers.map(r => <div key={r.id} className="flex flex-wrap items-center justify-between gap-2 border-b pb-2">
                <div><p>{r.name}</p><p className="text-muted-foreground text-sm">Skor {r.score ?? '—'} · {r.criteria_count} kriteria</p></div>
                {!decision_only && can_manage_sessions && ['interview','final_review'].includes(candidate.status) && !decision && <Button variant="outline" onClick={() => { setResetReason(''); setRemoving(r); }}>Hapus Sesi</Button>}
            </div>)}
        </CardContent></Card>}
        {decision_only && decision_summary && Object.keys(decision_summary.flags ?? {}).length > 0 && <Card><CardContent className="space-y-2 py-5">
            <h2 className="font-semibold">Catatan Sistem</h2>
            {Object.entries(decision_summary.flags).map(([key, value]) => <p key={key} className="text-sm">
                {key.replaceAll('_', ' ')} · <strong>{typeof value === 'object' ? JSON.stringify(value) : String(value)}</strong>
            </p>)}
        </CardContent></Card>}
        {decision_only && decision && <Card><CardContent className="space-y-2 py-5">
            <h2 className="font-semibold">Keputusan Telah Ditentukan</h2>
            <p>Hasil akhir · {decision.result === 'lolos' ? 'Lolos' : 'Tidak lolos'}</p>
            <p className="text-muted-foreground text-sm">Sistem · {decision.system_result === 'lolos' ? 'Lolos' : 'Tidak lolos'}</p>
            {decision.overridden && <p className="whitespace-pre-wrap text-sm">Override Keputusan Sistem · {decision.reason || '—'}</p>}
            {decision.result === 'lolos' && <div className="text-sm">
                {([['Role', decision.role], ['Divisi', decision.division], ['Posisi', decision.position], ['Batch', decision.batch]] as const)
                    .filter(([, value]) => value != null).map(([label, value]) => <p key={label}>{label} · {value}</p>)}
            </div>}
            <p className="text-muted-foreground text-sm">Diputuskan oleh {decision.decided_by}{decision.decided_at && ` pada ${decision.decided_at} WIB`}</p>
        </CardContent></Card>}
        {!decision_only && <><Dialog open={!!removing} onOpenChange={open => { if (!open) setRemoving(null); }}><DialogContent>
            <DialogHeader><DialogTitle>Remove Interviewer Session</DialogTitle>
                <DialogDescription>Sesi {removing?.name} akan dihapus dan nilai kandidat dihitung ulang.</DialogDescription>
            </DialogHeader>
            <form className="space-y-3" onSubmit={e => {
                e.preventDefault();
                if (!removing) return;
                router.post(base + '/remove-reviewer', { reviewer_id: removing.id, reason: resetReason }, {
                    preserveScroll: true, onSuccess: () => { setRemoving(null); setErrors({}); },
                    onError: e => setErrors(e as Record<string, string>),
                });
            }}>
                <Label htmlFor="remove-reason">Alasan</Label><Textarea id="remove-reason" required minLength={3} value={resetReason} onChange={e => setResetReason(e.target.value)} />
                {Object.values(errors).map((e,i) => <p key={i} className="text-destructive text-sm">{e}</p>)}
                <DialogFooter><Button type="submit" variant="destructive">Hapus Sesi</Button></DialogFooter>
            </form>
        </DialogContent></Dialog></>}
        {decision_only && !locked && !decision && <Card><CardContent className="space-y-3 py-5">
            <h2 className="font-semibold">Interview belum dikunci</h2>
            <p className="text-muted-foreground text-sm">Keputusan akhir tersedia setelah hasil interview dikunci.</p>
            {can_finish && ['interview', 'final_review'].includes(candidate.status) && <Button disabled={busy || summary < 2} onClick={() => {
                if (!window.confirm('Kunci hasil interview kandidat ini?')) return;
                setBusy(true);
                router.post(`/dashboard/candidate-decisions/${candidate.id}/lock`, {}, { onSuccess: () => router.visit(`/dashboard/candidate-decisions/${candidate.id}`),
                    onError: e => setErrors(e as Record<string, string>), onFinish: () => setBusy(false) });
            }}>Kunci Interview</Button>}
        </CardContent></Card>}
        {!decision_only && <>{can_manage_sessions && ['interview','final_review'].includes(candidate.status) && !decision &&
            <Button variant="outline" onClick={() => { setResetReason(''); setResetOpen(true); }}>Reset Interview</Button>}
        <Dialog open={resetOpen} onOpenChange={setResetOpen}><DialogContent>
            <DialogHeader><DialogTitle>Reset Interview</DialogTitle>
                <DialogDescription>Jawaban, pertanyaan, dan skor seluruh interviewer akan dihapus agar interview dapat diulang.</DialogDescription>
            </DialogHeader>
            <form className="space-y-3" onSubmit={e => {
                e.preventDefault();
                router.post(base + '/reset', { reason: resetReason, confirm_id: candidate.id }, {
                    preserveScroll: true, onSuccess: () => { setResetOpen(false); setErrors({}); },
                    onError: e => setErrors(e as Record<string, string>),
                });
            }}>
                <Label htmlFor="reset-reason">Alasan</Label><Textarea id="reset-reason" required minLength={3} value={resetReason} onChange={e => setResetReason(e.target.value)} />
                {Object.values(errors).map((e,i) => <p key={i} className="text-destructive text-sm">{e}</p>)}
                <DialogFooter><Button type="submit" variant="destructive">Reset Sesi</Button></DialogFooter>
            </form>
        </DialogContent></Dialog></>}
        {decision_summary && <Card><CardContent className="space-y-4 py-5">
            <h2 className="font-semibold">{decision_summary.preview ? 'Pratinjau Keputusan' : 'Final Decision'}</h2>
            {decision_only && <div className="grid gap-3 md:grid-cols-2">
                <div className="space-y-1 rounded-lg border p-4">
                    <p className="font-medium">Test Psychotest</p>
                    <p className="text-muted-foreground text-sm">Bobot 30%</p>
                    <p className="text-2xl font-semibold">{decision_summary.test}</p>
                    <p className="text-sm">Rekomendasi · {assessment?.decision?.replaceAll('_', ' ') ?? '—'}</p>
                </div>
                <div className="space-y-1 rounded-lg border p-4">
                    <p className="font-medium">Interview HR &amp; Recruitment</p>
                    <p className="text-muted-foreground text-sm">Bobot 60% + konsistensi 10%</p>
                    <p className="text-2xl font-semibold">{decision_summary.interview}</p>
                    <p className="text-sm">Grade · {decision_summary.grade.replaceAll('_', ' ') || '—'}</p>
                    <p className="text-sm">Konsistensi · {decision_summary.confidence}% · {decision_summary.reviewers} penilai</p>
                </div>
                <p className="text-muted-foreground text-sm md:col-span-2">Konsistensi menunjukkan kesepakatan nilai antarpenilai. Nilai tinggi berarti penilaian lebih seragam.</p>
            </div>}
            {!decision_only && <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                {[
                    ['Tes · 30%', decision_summary.test], ['Interview · 60%', decision_summary.interview.toFixed(1)],
                    ['Konsistensi · 10%', decision_summary.confidence.toFixed(1)], ['Total', decision_summary.combined.toFixed(1)],
                ].map(([label, value]) => <div key={label}><p className="text-muted-foreground text-sm">{label}</p><p className="font-medium">{value}</p></div>)}
            </div>}
            {decision_only && <div className="rounded-lg border p-4">
                <p className="font-medium">Skor Gabungan Sistem</p>
                <p className="text-2xl font-semibold">{decision_summary.combined}</p>
                <p className="text-muted-foreground text-sm">Interview 60% + Test 30% + Konsistensi 10%</p>
            </div>}
            {decision_summary.preview ? <p className="text-muted-foreground text-sm">Nilai berasal dari penilaian HR yang sudah masuk. Nilai final mengikuti hasil saat interview dikunci.</p>
                : <p>Rekomendasi · {decision_summary.recommendation === 'lolos' ? 'Lolos' : 'Tidak lolos'}</p>}
            {!decision_only && decision && <p>Keputusan · {decision.result} {decision.reason && `· ${decision.reason}`}</p>}
            {can_finish && !decision_summary.preview && candidate.status === 'final_review' && !decision && <form className="space-y-3" onSubmit={e => {
                e.preventDefault();
                if (!window.confirm('Simpan keputusan akhir kandidat?')) return;
                const data = { result: chosenResult, ...(reason.trim() && (!decision_only || overrideDecision) ? { reason } : {}),
                    ...(chosenResult === 'lolos' ? (candidate.track === 'medical_candidate' ? { pin, position, batch: Number(batch) } : { division, role, ...(pin && { pin }) }) : {}) };
                if (decision_only) {
                    setBusy(true);
                    router.post(`/dashboard/candidate-decisions/${candidate.id}`, data, { preserveScroll: true,
                        onError: e => setErrors(e as Record<string, string>), onFinish: () => setBusy(false) });
                } else post('/decision', data);
            }}>
                {decision_only ? <>
                    <div className="space-y-1 rounded-lg border p-3">
                        <p className="font-medium">Keputusan Sistem Otomatis</p>
                        <p>{decision_summary.recommendation === 'lolos' ? 'Lolos' : 'Tidak lolos'}</p>
                        <p className="text-muted-foreground text-sm">Citizen ID · {candidate.citizen || '—'} · Jenis kelamin · {candidate.gender || '—'}</p>
                    </div>
                    <label className="flex items-center gap-2 text-sm font-medium">
                        <Checkbox  checked={overrideDecision} onCheckedChange={e => setOverrideDecision(e)} />
                        {decision_summary.recommendation === 'lolos' ? 'Tidak diloloskan karena alasan tertentu' : 'Loloskan dengan catatan'}
                    </label>
                </> : <>
                    <Label htmlFor="decision">Keputusan</Label>
                    <FormSelect id="decision" className={nativeSelectClass()} value={finalResult} onValueChange={selectedValue => setFinalResult(selectedValue)}>
                        <option value="lolos">Lolos</option><option value="tidak_lolos">Tidak lolos</option>
                    </FormSelect>
                </>}
                {chosenResult === 'lolos' && <>
                    {candidate.track === 'medical_candidate' ? <><Label htmlFor="position">Posisi</Label>
                        <FormSelect id="position" className={nativeSelectClass()} value={position} onValueChange={selectedValue => setPosition(selectedValue)}>
                            {['trainee','paramedic','co_asst','general_practitioner','specialist'].map(p => <option key={p}>{p}</option>)}
                        </FormSelect><Label htmlFor="batch">Batch</Label><Input id="batch" type="number" min={1} max={26} required value={batch} onChange={e => setBatch(e.target.value)} /></> : <>
                        <Label htmlFor="role">Role Final</Label>
                        <FormSelect id="role" className={nativeSelectClass()} value={role} onValueChange={selectedValue => setRole(selectedValue)}>
                            <option>Probation Manager</option><option>Assisten Manager</option>
                        </FormSelect><Label htmlFor="division">Divisi</Label>
                        <FormSelect id="division" className={nativeSelectClass()} value={division} onValueChange={selectedValue => setDivision(selectedValue)}>
                            {['Medis','Executive','Secretary','Human Capital','Disciplinary Committee','Human Resource','General Affair','Medical Affair','Forensic'].map(d => <option key={d}>{d}</option>)}
                        </FormSelect></>}
                    {candidate.track === 'assistant_manager' && <p>Akun staf yang cocok akan dipromosikan dengan PIN lama. Isi PIN hanya untuk pelamar lama tanpa akun.</p>}
                    <Label htmlFor="pin">PIN akun baru</Label><Input id="pin" type="password" inputMode="numeric" pattern="[0-9]{4}" required={candidate.track === 'medical_candidate'} autoComplete="new-password" value={pin} onChange={e => setPin(e.target.value)} />
                </>}
                {(!decision_only || overrideDecision) && <>
                    <Label htmlFor="reason">{decision_only
                        ? chosenResult === 'lolos' ? 'Catatan Pelolosan' : 'Alasan Tidak Diloloskan'
                        : 'Alasan perubahan rekomendasi'}</Label>
                    <Textarea id="reason" required={chosenResult !== decision_summary.recommendation} minLength={3}
                        value={reason} onChange={e => setReason(e.target.value)} />
                </>}
                <Button type="submit" disabled={busy}>Simpan Keputusan</Button>
            </form>}
        </CardContent></Card>}
        {Object.entries(errors).map(([k,v]) => <p className="text-destructive text-sm" key={k}>{v}</p>)}
    </main></AppShell></>;
}
