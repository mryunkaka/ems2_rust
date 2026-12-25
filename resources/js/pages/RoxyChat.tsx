import { useRoxyQueue } from '@/lib/roxy-queue';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Bubble, BubbleContent } from '@/components/reui/bubble';
import { Sheet, SheetContent, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { ArrowUp, History, LoaderCircle, MessageSquare, Search, Sparkles, SquarePen, Trash2 } from 'lucide-react';
import { Textarea } from '@/components/ui/textarea';
import { ChatComposer } from '@/components/chat-composer';
import { Input } from '@/components/ui/input';
import { RoxyAnswer, RoxyAnswerActions } from '@/components/roxy-answer';

type Conversation = { id: number; title: string; updated: string | null };
type Message = { id: number; sender: string; content: string; created: string | null; can_correct: boolean; answer_source: string | null };
function CorrectionForm({ id }: { id: number }) {
    const [open, setOpen] = useState(false);
    const form = useForm({ corrected_answer: '' });
    return <div className="mt-2">
        <Button type="button" size="sm" variant="ghost" onClick={() => setOpen(!open)}>{open ? 'Batal' : 'Koreksi jawaban'}</Button>
        {open && <form className="mt-2 space-y-2" onSubmit={e => { e.preventDefault(); form.post('/dashboard/roxy-chat/messages/' + id + '/correction', { preserveScroll: true, onSuccess: () => { form.reset(); setOpen(false); } }); }}>
            <Textarea aria-label="Usulan koreksi" placeholder="Tulis koreksi minimal 10 karakter..." minLength={10} maxLength={8000} required value={form.data.corrected_answer} onChange={e => form.setData('corrected_answer', e.target.value)} />
            {form.errors.corrected_answer && <p role="alert" className="text-destructive text-sm">{form.errors.corrected_answer}</p>}
            <Button type="submit" size="sm" disabled={form.processing || form.data.corrected_answer.trim().length<10}>Kirim untuk review</Button>
        </form>}
    </div>;
}
type QueueStatus = { job_id: number; status: string; position: number | null; error: string | null };
type Props = { provider?: string | null; conversations: Conversation[]; messages?: Message[]; selected?: number; active: boolean; pending?: QueueStatus | null };

export default function RoxyChat({ conversations, messages = [], selected, active, pending, provider }: Props) {
    const { status } = usePage<{ status?: string }>().props;
    const form = useForm({ message: '', conversation_id: selected ?? null as number | null });
    const submission=useRef<{id:string;message:string;conversation:number|null} | null>(null);
    function send() {
        const message=form.data.message.trim();
        const conversation=selected ?? null;
        if (!active || processing || form.processing || !message || Array.from(message).length>4000) return;
        if (!submission.current || submission.current.message!==message || submission.current.conversation!==conversation) {
            const id=Array.from(crypto.getRandomValues(new Uint8Array(16)),byte=>byte.toString(16).padStart(2,'0')).join('');
            submission.current={id,message,conversation};
        }
        const client_request_id=submission.current.id;
        form.transform(()=>({message,conversation_id:conversation,client_request_id}));
        form.post('/dashboard/roxy-chat',{onSuccess:()=>{
            submission.current=null;
            form.setData({message:'',conversation_id:conversation});
        }});
    }
    const [query, setQuery] = useState('');
    const visibleConversations = conversations.filter(c => (c.title || 'Percakapan').toLowerCase().includes(query.trim().toLowerCase()));
    const [draftFor, setDraftFor] = useState<number | undefined>(selected);
    const processing = pending?.status === 'queued' || pending?.status === 'running';
    const queueNotice = useRoxyQueue(pending?.status === 'queued' ? pending.job_id : undefined);
    const last = messages.at(-1);
    useEffect(() => {
        if (!selected || !processing) return;
        const timer = window.setInterval(() => router.reload({ only: ['messages', 'pending', 'conversations'] }), 3000);
        return () => window.clearInterval(timer);
    }, [selected, processing]);
    if (draftFor !== selected) {
        setDraftFor(selected);
        form.setData({ message: '', conversation_id: selected ?? null });
    }
    const [openHistory, setOpenHistory] = useState(false);
    const thread = useRef<HTMLDivElement>(null);
    const composer = useRef<HTMLTextAreaElement>(null);
    useEffect(() => {
        if (thread.current) thread.current.scrollTop = thread.current.scrollHeight;
    }, [selected, last?.id, processing]);
    const history = <div className="flex h-full min-h-0 flex-col gap-3 p-3">
        <Button className="justify-start gap-2" render={<Link href="/dashboard/roxy-chat" onClick={() => setOpenHistory(false)} />}><SquarePen />Percakapan baru</Button>
        <div className="relative">
            <Search aria-hidden className="text-muted-foreground absolute top-1/2 left-3 size-4 -translate-y-1/2" />
            <Input type="search" className="pl-9" aria-label="Cari percakapan Roxy" placeholder="Cari percakapan…" value={query} onChange={e => setQuery(e.target.value)} />
        </div>
        <h2 className="text-muted-foreground px-2 pt-2 text-xs font-medium">Riwayat percakapan</h2>
        <nav aria-label="Percakapan Roxy" className="min-h-0 flex-1 space-y-1 overflow-y-auto">
            {!visibleConversations.length && <p className="text-muted-foreground px-2 text-sm">{query ? 'Percakapan tidak ditemukan.' : 'Belum ada percakapan.'}</p>}
            {visibleConversations.map(c => <div key={c.id} className={'group flex items-center gap-1 rounded-lg pr-1 ' + (selected === c.id ? 'bg-primary/10 text-primary' : 'hover:bg-muted')}>
                <Link onClick={() => setOpenHistory(false)} aria-current={selected === c.id ? 'page' : undefined} className="flex min-w-0 flex-1 items-center gap-2 p-2.5 text-sm" href={'/dashboard/roxy-chat/' + c.id}>
                    <MessageSquare className="size-4 shrink-0 opacity-70" /><span className="truncate">{c.title || 'Percakapan'}</span>
                </Link>
                <Button size="icon-sm" variant="ghost" className="text-muted-foreground hover:text-destructive lg:opacity-0 lg:group-hover:opacity-100 lg:group-focus-within:opacity-100" aria-label={'Hapus percakapan ' + c.title} onClick={() => { if (confirm('Hapus percakapan ini?')) router.post('/dashboard/roxy-chat/' + c.id + '/delete'); }}><Trash2 /></Button>
            </div>)}
        </nav>
        {!!conversations.length && <Button className="text-muted-foreground hover:text-destructive justify-start gap-2" variant="ghost" onClick={() => {
            if (confirm('Hapus semua percakapan Roxy Anda di unit ini? Tindakan ini tidak dapat dibatalkan.')) router.post('/dashboard/roxy-chat/history/delete');
        }}><Trash2 />Hapus semua percakapan</Button>}
    </div>;
    return <><Head title="Roxy Assistant" /><AppShell>
        <main className="bg-background flex h-[calc(100dvh-4rem)] min-w-0 overflow-hidden rounded-xl border shadow-xs md:h-[calc(100dvh-5rem)]">
            <aside className="bg-muted/30 hidden w-64 shrink-0 border-r lg:block">{history}</aside>
            <section className="flex min-w-0 flex-1 flex-col">
                <header className="flex h-16 shrink-0 items-center gap-3 border-b px-3 sm:px-5">
                    <Button variant="ghost" size="icon" className="lg:hidden" aria-label="Buka riwayat" onClick={() => setOpenHistory(true)}><History /></Button>
                    <Sheet open={openHistory} onOpenChange={setOpenHistory}>
                        <SheetContent side="left"><SheetHeader><SheetTitle>Roxy Assistant</SheetTitle></SheetHeader>{history}</SheetContent>
                    </Sheet>
                    <span className="bg-primary text-primary-foreground hidden size-9 place-items-center rounded-xl sm:grid"><Sparkles className="size-5" /></span>
                    <div className="min-w-0 flex-1"><h1 className="truncate text-sm font-semibold">Roxy Assistant</h1>
                        <p className="text-muted-foreground flex items-center gap-1.5 text-xs"><span className={'size-1.5 shrink-0 rounded-full ' + (active ? 'bg-emerald-500' : 'bg-amber-500')} /><span className="truncate">{active ? provider || 'Asisten EMS' : 'Tidak tersedia'}</span></p>
                    </div>
                    <Button size="icon" variant="outline" aria-label="Percakapan baru" className="lg:hidden" render={<Link href="/dashboard/roxy-chat" />}><SquarePen /></Button>
                </header>
                <div ref={thread} role="log" aria-label="Isi percakapan" className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
                  <div className="mx-auto flex min-h-full w-full max-w-3xl flex-col gap-6 px-4 py-6 sm:px-6">
                    {status && <p role="status" className="text-sm">{status}</p>}
                    {!active && <p role="status" className="text-muted-foreground text-sm">Layanan AI belum tersedia. Riwayat tetap bisa dibaca. <Button variant="outline" size="sm" onClick={() => router.reload({ only: ['active'] })}>Periksa lagi</Button></p>}
                    {!messages.length && !processing && <div className="my-auto flex flex-col items-center gap-4 py-5">
                        <span className="bg-primary/10 text-primary grid size-14 place-items-center rounded-2xl"><Sparkles className="size-7" /></span>
                        <h2 className="text-center text-xl font-semibold tracking-tight sm:text-2xl">Apa yang bisa Roxy bantu?</h2>
                        <div className="flex flex-wrap justify-center gap-2">
                            {['Cara mengisi rekam medis', 'Aturan jam duty', 'Cara menghitung bonus farmasi'].map(topic =>
                                <Button key={topic} disabled={!active} variant="outline" className="h-auto whitespace-normal rounded-full py-2 text-left text-xs" onClick={() => { form.setData('message', topic); composer.current?.focus(); }}>{topic}</Button>)}
                        </div>
                    </div>}
                    {messages.map(m => m.sender === 'user' ?
                        <Bubble key={m.id} align="end" variant="muted" aria-label="Anda"><BubbleContent className="rounded-2xl rounded-br-md px-4 py-3 [overflow-wrap:anywhere]"><RoxyAnswer text={m.content} /></BubbleContent></Bubble>
                        : <article key={m.id} className="flex min-w-0 items-start gap-3">
                            <span className="bg-primary/10 text-primary grid size-8 shrink-0 place-items-center rounded-full"><Sparkles className="size-4" /></span>
                            <div className="min-w-0 flex-1 space-y-1.5 pt-1 text-sm leading-relaxed [overflow-wrap:anywhere]">
                                <h2 className="font-semibold">Roxy</h2><RoxyAnswer text={m.content} />
                                {m.sender === 'bot' && <RoxyAnswerActions text={m.content} source={m.answer_source} />}
                                {m.can_correct && <CorrectionForm id={m.id} />}
                            </div>
                        </article>)}
                {processing && <p role="status" className="text-muted-foreground text-sm">{queueNotice || (pending?.position ? 'Menunggu antrean · posisi ' + pending.position : 'Roxy sedang memproses pertanyaan…')}</p>}
                {pending?.status === 'failed' && last?.sender === 'user' && <div role="alert" className="space-y-2 text-sm">
                    <p>{pending.error || 'Pemrosesan gagal. Silakan kirim ulang.'}</p>
                    <Button type="button" size="sm" variant="outline" disabled={!!form.data.message || form.processing} onClick={() => form.setData('message', last.content)}>Gunakan kembali pertanyaan</Button>
                </div>}
                  </div>
                </div>
                <div className="mx-auto w-full max-w-3xl shrink-0 px-3 pb-3 sm:px-6 sm:pb-5">
                    <form className="bg-background focus-within:border-primary/50 rounded-2xl border p-2 shadow-sm transition-colors" onSubmit={e => { e.preventDefault(); send(); }}>
                        <ChatComposer ref={composer} className="max-h-[25dvh] min-h-12 overflow-y-auto border-0 bg-transparent px-2 py-2 focus-visible:ring-0" disabled={!active || form.processing} aria-label="Pesan" placeholder="Tanyakan sesuatu kepada Roxy…" maxLength={4000} required value={form.data.message} onChange={e => form.setData('message', e.target.value)} />
                        <div className="text-muted-foreground flex items-center gap-3 pl-2 text-xs">
                            <span className="hidden sm:inline">Enter untuk kirim · Shift + Enter untuk baris baru</span>
                            <span className="ml-auto tabular-nums">{form.data.message.length} / 4000</span>
                            <Button type="submit" size="icon" className="rounded-full" aria-label="Kirim" title="Kirim" disabled={!active || processing || form.processing || !form.data.message.trim()}>{processing || form.processing ? <LoaderCircle className="animate-spin" /> : <ArrowUp className="size-5" />}</Button>
                        </div>
                    </form>
                    {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                </div>
            </section>
        </main>
    </AppShell></>;
}
