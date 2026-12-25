import { csrfHeaders } from '@/lib/csrf';
import { Review, type Correction } from './RoxyCorrections';
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription } from '@/components/ui/dialog';
import { Table, TableHeader, TableRow, TableBody, TableCell } from '@/components/ui/table';
import { Head, Link, router } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { useSearchableTable } from '@/components/table-pagination';

type Usage={id:number;date:string;user:string|null;model:string;feature:string;input:number|null;output:number|null;total:number|null;estimated:boolean;input_estimated:boolean;output_estimated:boolean;success:boolean;latency:number|null;status:number|null};
type Conversation={medic_id:number;id:number;user:string;title:string|null;date:string|null;count:number};
type Message={id:number;sender:string;content:string;date:string};
type Props={kind:'usage'|'conversations';logs?:Usage[];conversations?:Conversation[];selected?:number;messages?:Message[];corrections?:Correction[];can_review?:boolean};
type Job = { requester_name:string; task_detail:string; started_at?:string; queued_at?:string };
type Queue = { ok:boolean; counts:{queued:number;running:number;failed:number}; active:Job[]; queued:Job[]; max_concurrent:number };

function QueueMonitor() {
    const [queue,setQueue] = useState<Queue>();
    const [error,setError] = useState(false);
    useEffect(()=>{
        const controller = new AbortController();
        const {signal} = controller;
        let timer:ReturnType<typeof setTimeout>;
        let working=false;
        async function wakeWorker() {
            if (working) return;
            working=true;
            try {
                const work=await fetch('/ajax/ai_queue_work.php',{method:'POST',signal,cache:'no-store',
                    headers:{Accept:'application/json',...csrfHeaders()}});
                if (!work.ok || !(await work.json()).ok) throw new Error();
            } catch {
                if (!signal.aborted) setError(true);
            } finally {
                working=false;
            }
        }
        async function poll() {
            try {
                if (document.hidden) return;
                const response = await fetch('/ajax/ai_usage_queue_status.php',{signal,cache:'no-store',headers:{Accept:'application/json'}});
                if (response.status===403 || response.status===401) {
                    setQueue(undefined);
                    controller.abort();
                    return;
                }
                if (!response.ok) throw new Error();
                const data:Queue = await response.json();
                if (!data.ok) throw new Error();
                setQueue(data);
                setError(false);
                if (data.counts.queued && data.counts.running<data.max_concurrent) {
                    void wakeWorker();
                }
            } catch {
                if (!signal.aborted) setError(true);
            } finally {
                if (!signal.aborted) timer=setTimeout(poll,5000);
            }
        }
        void poll();
        return ()=>{controller.abort();clearTimeout(timer);};
    },[]);
    if (!queue && !error) return null;
    return <Card><CardContent className="space-y-3">
        <h2 className="font-semibold">Proses AI</h2>
        {error && <p role="alert">Pembaruan antrean gagal. Sistem akan mencoba lagi.</p>}
        {queue && <>
            <p>{queue.counts.queued} menunggu · {queue.counts.running} berjalan · {queue.counts.failed} gagal</p>
            <div className="grid gap-4 md:grid-cols-2">{(['active','queued'] as const).map(key=><section key={key}>
                <h3 className="font-medium">{key==='active'?'Sedang dikerjakan':'Menunggu giliran'}</h3>
                {!queue[key].length && <p className="text-muted-foreground text-sm">Tidak ada pekerjaan.</p>}
                {queue[key].map((job,i)=><p className="border-b py-2 text-sm" key={i}>{job.requester_name} · {job.task_detail} · {job.started_at ?? job.queued_at}</p>)}
                {key==='queued' && queue.counts.queued>queue.queued.length && <p>+{queue.counts.queued-queue.queued.length} pekerjaan lain</p>}
            </section>)}</div>
            <p className="text-muted-foreground text-sm">Diperbarui setiap 5 detik selama halaman aktif.</p>
        </>}
    </CardContent></Card>;
}

const purposes:Record<string,string> = {
    roxy_chat:'Chat Roxy',roxy_chat_deep_research:'Riset mendalam Roxy',work_anniversary_greeting:'Ucapan masa kerja',
    work_anniversary_image:'Gambar ucapan masa kerja',training_group_identity_generator:'Pembuatan identitas kelompok training',
    interview_question_pack:'Pembuatan pertanyaan interview',clinical_medical_record_validation:'Audit rekam medis',
    clinical_medical_record_validation_dummy:'Uji dummy audit rekam medis',
};
function purpose(feature:string) {
    const key=feature.trim().toLowerCase();
    if (purposes[key]) return purposes[key];
    const track=key.includes('assistant_manager')?'assistant manager':'medis';
    if (key.startsWith('candidate_summary_')) return 'Ringkasan kandidat '+track;
    if (key.includes('assessment_audit')) return 'Audit assessment kandidat '+track;
    if (key.includes('interview')) return 'Keperluan interview kandidat';
    return key.replace(/[_-]+/g,' ') || 'Penggunaan AI';
}
function tokens(n:number|null,estimated:boolean) {
    return n===null ? '—' : (estimated?'≈':'')+n.toLocaleString('id-ID');
}

export default function AiMonitoring({kind,logs=[],conversations=[],selected,messages=[],corrections=[],can_review=false}:Props) {
    const title=kind==='usage'?'AI Usage Monitoring':'Roxy Conversation Monitoring';
    const usage=useSearchableTable(logs,{
        'Tanggal & jam':r=>r.date,Pengguna:r=>r.user,Model:r=>r.model,'Dipakai untuk':r=>purpose(r.feature),
        Input:r=>r.input,Output:r=>r.output,'Total token':r=>r.total,Status:r=>r.success?'Berhasil':'Gagal',
        HTTP:r=>r.status,'Durasi (ms)':r=>r.latency,
    },'Cari riwayat pemakaian AI',r=>[r.feature,r.estimated?'Estimasi':''],{key:'Tanggal & jam',descending:true},25);
    const grouped = new Map<number, Conversation[]>();
    for (const chat of conversations) {
        const group=grouped.get(chat.medic_id);
        if (group) group.push(chat);
        else grouped.set(chat.medic_id,[chat]);
    }
    const chats=useSearchableTable([...grouped.values()],{
        Pengguna:g=>g[0].user,Percakapan:g=>g.length,Terakhir:g=>g[0].date,Pesan:g=>g.reduce((n,c)=>n+c.count,0),
    },'Cari medis atau judul percakapan',g=>g.map(c=>c.title));
    const current=conversations.find(c=>c.id===selected);
    return <><Head title={title} /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header><h1 className="text-2xl font-semibold">{title}</h1><p className="text-muted-foreground text-sm">{kind==='usage'?'Riwayat pemakaian token dan status permintaan AI.':'Pantau percakapan Roxy pada unit Anda.'}</p></header>
        {kind==='usage' ? <>
            <QueueMonitor />
            <div className="grid gap-3 md:grid-cols-3">
                <Card><CardContent>Pemanggilan model dalam riwayat<p className="text-xl">{logs.length.toLocaleString('id-ID')}</p></CardContent></Card>
                <Card><CardContent>Token termasuk estimasi<p className="text-xl">{logs.reduce((sum,r)=>sum+(r.total??0),0).toLocaleString('id-ID')}</p></CardContent></Card>
                <Card><CardContent>Pemakaian terakhir<p>{logs[0]?.date ?? '—'} · {logs[0]?.model ?? '—'}</p></CardContent></Card>
            </div>
            <p className="text-muted-foreground text-sm">Riwayat pengguna di unit Anda. Tanda ≈ menunjukkan estimasi token.</p>
        </> : <div className="flex flex-wrap gap-2">
            <Button variant="outline" render={<Link href="/dashboard/roxy-chat"/>}>Chat Roxy Saya</Button>
            {can_review && <Button variant="outline" render={<Link href="/dashboard/roxy-corrections"/>}>Riwayat koreksi Roxy</Button>}
        </div>}
        <Card><CardContent className="space-y-4">
            {kind==='usage' ? usage.controls : <>{chats.controls}{chats.sortControls}</>}
            {kind==='usage' ? <div className="min-w-0"><Table className="w-full text-left text-sm"><TableHeader><TableRow className="bg-sky-100/80">
                {['Tanggal & jam','Pengguna','Model','Dipakai untuk','Input','Output','Total token','Status','HTTP','Durasi (ms)'].map(usage.heading)}
            </TableRow></TableHeader><TableBody>{usage.rows.map(r=><TableRow key={r.id} className="border-b">
                {[r.date,r.user??'—',r.model,purpose(r.feature),tokens(r.input,r.input_estimated),tokens(r.output,r.output_estimated),tokens(r.total,r.estimated),r.success?'Berhasil':'Gagal',r.status??'—',r.latency??'—'].map((v,i)=><TableCell key={i} className="whitespace-nowrap p-3">{v}</TableCell>)}
            </TableRow>)}</TableBody></Table>{!usage.filtered.length&&<p className="text-muted-foreground p-4">Tidak ada riwayat.</p>}</div> :
            <div className="space-y-4">
                {!chats.total && <p>Tidak ada percakapan yang sesuai.</p>}
                {chats.rows.map(group=><section key={group[0].medic_id} className="space-y-2">
                    <h2 className="font-semibold">{group[0].user} · {group.length} percakapan</h2>
                    {group.map(c=><div key={c.id} className="flex flex-wrap items-center justify-between gap-2 rounded-xl border p-3">
                        <div><p>{c.title||'Percakapan'}</p><p className="text-muted-foreground text-sm">{c.count} pesan · {c.date ?? '—'}</p></div>
                        <Button variant="outline" render={<Link preserveState preserveScroll href={'/dashboard/roxy-monitoring/'+c.id} />}>Lihat</Button>
                    </div>)}
                </section>)}
                <Dialog open={!!current} onOpenChange={open=>{if(!open)router.get('/dashboard/roxy-monitoring',{},{preserveState:true,preserveScroll:true,replace:true});}}>
                    <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
                        <DialogHeader><DialogTitle>{current?.user} · {current?.title||'Percakapan'}</DialogTitle>
                            <DialogDescription>{messages.length} pesan</DialogDescription></DialogHeader>
                        {!messages.length && <p>Tidak ada pesan.</p>}
                        {messages.map(m=><div key={m.id} className={'rounded-xl border p-3 '+(m.sender==='user'?'bg-muted':'')}>
                            <p className="text-muted-foreground text-xs">{m.sender==='user'?'Medis':'Roxy'} · {m.date}</p>
                            <p className="break-words whitespace-pre-wrap text-sm">{m.content}</p>
                        </div>)}
                    </DialogContent>
                </Dialog>
            </div>}
        </CardContent></Card>
        {kind==='conversations' && <section className="space-y-3">
            <h2 className="font-semibold">Koreksi jawaban menunggu review ({corrections.length})</h2>
            {!corrections.length && <p>Belum ada koreksi yang menunggu review.</p>}
            {corrections.map(c=><Review key={c.id} correction={c} canReview={can_review}/>)}
        </section>}
    </main></AppShell></>;
}
