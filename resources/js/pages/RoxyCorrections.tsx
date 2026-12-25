import { useState } from 'react';
import { Input } from '@/components/ui/input';
import { Head, useForm, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Textarea } from '@/components/ui/textarea';

export type Correction = { id: number; question: string; wrong: string; answer: string; submitter: string; status: string; note: string | null; reviewer: string | null; date: string };

export function Review({ correction, canReview=true }: { correction: Correction; canReview?:boolean }) {
    const form = useForm({ decision: 'verify', note: '' });
    return <Card><CardContent className="space-y-3">
        <div className="flex flex-wrap justify-between gap-2"><p className="font-medium">{correction.submitter} · {correction.date}</p><span className="text-muted-foreground text-sm">{correction.status}</span></div>
        {[['Pertanyaan', correction.question], ['Jawaban Roxy', correction.wrong], ['Usulan koreksi', correction.answer]].map(([label, value]) =>
            <div key={label}><p className="text-muted-foreground text-sm">{label}</p><p className="break-words whitespace-pre-wrap">{value}</p></div>)}
        {correction.status === 'pending' && !canReview ? <p>Menunggu peninjauan manager.</p> : correction.status === 'pending' ? <form className="space-y-2" onSubmit={e => { e.preventDefault(); const decision = (e.nativeEvent as SubmitEvent).submitter?.getAttribute('value') ?? 'verify'; form.transform(data => ({ ...data, decision })); form.post('/dashboard/roxy-corrections/' + correction.id + '/review', { preserveScroll: true }); }}>
            <Textarea placeholder="Alasan review minimal 5 karakter" required minLength={5} maxLength={2000} value={form.data.note} onChange={e => form.setData('note', e.target.value)} />
            {Object.values(form.errors).map((error, i) => <p key={i} role="alert" className="text-destructive text-sm">{String(error)}</p>)}
            <div className="flex gap-2">
                <Button type="submit" disabled={form.processing || form.data.note.trim().length<5} value="verify">Setujui</Button>
                <Button type="submit" variant="destructive" disabled={form.processing || form.data.note.trim().length<5} value="reject">Tolak</Button>
            </div>
        </form> : <p className="text-muted-foreground text-sm">{correction.reviewer} · {correction.note}</p>}
    </CardContent></Card>;
}

export default function RoxyCorrections({ corrections }: { corrections: Correction[] }) {
    const {status}=usePage<{status?:string}>().props;
    const [query,setQuery]=useState('');
    const [filter,setFilter]=useState('all');
    const visible=corrections.filter(c=>(filter==='all' || filter===c.status) &&
        [c.question,c.wrong,c.answer,c.submitter,c.reviewer,c.note].join(' ').toLowerCase().includes(query.trim().toLowerCase()));
    return <><Head title="Answer Corrections"  /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">Answer Corrections</h1><p className="text-muted-foreground text-sm">Tinjau usulan koreksi jawaban Roxy pada unit Anda.</p></header>
        {status && <p role="status">{status}</p>}
        <Input type="search" aria-label="Cari koreksi" placeholder="Cari pertanyaan, jawaban, atau pengusul" value={query} onChange={e=>setQuery(e.target.value)} />
        <div className="flex flex-wrap gap-2">{Object.entries({all:'Semua',pending:'Menunggu',verified:'Disetujui',rejected:'Ditolak'}).map(([key,label])=>
            <Button type="button" key={key} variant={filter===key ? 'default' : 'outline'} aria-pressed={filter===key} onClick={()=>setFilter(key)}>
                {label} ({key==='all' ? corrections.length : corrections.filter(c=>c.status===key).length})
            </Button>)}</div>
        {corrections.length>0 && !visible.length && <p>Tidak ada koreksi yang sesuai.</p>}
        {!corrections.length && <p className="text-muted-foreground">Belum ada koreksi.</p>}
        {visible.map(c => <Review key={c.id} correction={c} />)}
    </main></AppShell></>;
}
