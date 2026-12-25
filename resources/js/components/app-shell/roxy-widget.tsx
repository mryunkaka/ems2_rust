import { useRoxyQueue } from '@/lib/roxy-queue';
import { Textarea } from '@/components/ui/textarea';
import { Link, usePage } from '@inertiajs/react';
import { Bot, History, Plus, Send, Trash2 } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { RoxyAnswer, RoxyAnswerActions } from '@/components/roxy-answer';
import { Button, buttonVariants } from '@/components/ui/button';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { ChatComposer } from '@/components/chat-composer';
import { Input } from '@/components/ui/input';

type Conversation = { id: number; title: string | null; last_message_at: string | null };
type Message = { expression_tag?: string | null; reply_to_message_id?: number | null; id: number; sender: 'user' | 'bot'; content: string; answer_source?: string | null };
type Pending = { job_id: number; error?: string | null; status: string; user_message_id: number; position: number | null };

async function request(path: string, body?: object) {
    const token = document.cookie.split('; ').find(cookie => cookie.startsWith('XSRF-TOKEN='))?.slice(11);
    const response = await fetch(path, {
        method: body ? 'POST' : 'GET',
        credentials: 'same-origin',
        cache: 'no-store',
        headers: { Accept: 'application/json', ...(body ? {
            'Content-Type': 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}),
        } : {}) },
        ...(body ? { body: JSON.stringify(body) } : {}),
    });
    if (response.redirected) throw new Error('Sesi berakhir. Silakan login kembali.');
    const data = await response.json().catch(() => null);
    if (!response.ok || !data?.success) throw new Error(data?.message ?? 'Roxy belum dapat dihubungi.');
    return data;
}

const expressions = new Map([
    ['netral', 'Siap membantu'], ['thinking', 'Sedang berpikir'], ['happy', 'Senang membantu'],
    ['empathetic', 'Memahami situasimu'], ['alert', 'Perlu perhatian'], ['confused', 'Butuh klarifikasi'],
]);

export function RoxyWidget() {
    const { props, url } = usePage<{ current_account?: { id: number } | null }>();
    const [open, setOpen] = useState(false);
    const [history, setHistory] = useState(false);
    const [conversations, setConversations] = useState<Conversation[]>([]);
    const [selected, setSelected] = useState<number | null>(null);
    const [messages, setMessages] = useState<Message[]>([]);
    const [query, setQuery] = useState('');
    const [failedMessage, setFailedMessage] = useState('');
    const [loading, setLoading] = useState(false);
    const drafts = useRef(new Map<number | null, string>());
    const initialized = useRef(false);
    const revision = useRef(0);
    const visible = conversations.filter(c => (c.title || 'Percakapan').toLowerCase().includes(query.trim().toLowerCase()));
    const [active, setActive] = useState<boolean | null>(null);
    const [position, setPosition] = useState<number | null>(null);
    const [pending, setPending] = useState(false);
    const [provider, setProvider] = useState('');
    const [failure, setFailure] = useState('');
    const [job, setJob] = useState<number>();
    const queueNotice = useRoxyQueue(open && pending ? job : undefined);
    const composer = useRef<HTMLTextAreaElement>(null);
    const [busy, setBusy] = useState(false);
    const [sending, setSending] = useState('');
    const [text, setText] = useState('');
    const [error, setError] = useState('');
    const requestId = useRef<string | null>(null);
    const selectedRef = useRef<number | null>(null);
    const end = useRef<HTMLDivElement>(null);
    const select = useCallback((id: number | null) => {
        initialized.current = true;
        revision.current++;
        setFailedMessage(''); setFailure(''); setJob(undefined); setQuery(''); setPosition(null);
        setText(drafts.current.get(id) ?? '');
        setLoading(id !== null);
        selectedRef.current = id;
        setSelected(id); setMessages([]); setPending(false); setError(''); setHistory(false);
        requestId.current = null;
    }, []);
    const loadList = useCallback(async () => {
        const data = await request('/ajax/roxy_conversations.php?action=list');
        setActive(data.active === true);
        setProvider(data.provider ?? '');
        setConversations(data.conversations as Conversation[]);
        return data.conversations as Conversation[];
    }, []);
    const loadMessages = useCallback(async (id: number) => {
        const version = ++revision.current;
        const data = await request('/ajax/roxy_conversations.php?action=messages&conversation_id=' + id);
        if (selectedRef.current !== id || revision.current !== version) return;
        setLoading(false);
        setMessages(data.messages as Message[]);
        const jobs = data.pending_jobs as Pending[];
        const waiting = jobs.find(job => job.status === 'queued' || job.status === 'running');
        setPending(!!waiting);
        setJob(waiting?.status === 'queued' ? waiting.job_id : undefined);
        setPosition(waiting?.position ?? null);
        const last = (data.messages as Message[]).at(-1);
        const failed = last?.sender === 'user' ? jobs.find(job => job.status === 'failed' && job.user_message_id === last.id) : undefined;
        setFailure(failed?.error ?? '');
        setFailedMessage(failed && last ? last.content : '');
    }, []);

    useEffect(() => {
        if (!open) return;
        let cancelled = false;
        void loadList().then(list => {
            if (!cancelled && !initialized.current && selectedRef.current === null && list.length) select(list[0].id);
        }).catch(e => { if (!cancelled) setError(e.message); });
        return () => { cancelled = true; };
    }, [open, loadList, select]);
    useEffect(() => {
        if (!open || selected === null) return;
        let cancelled = false;
        let fetching = false;
        async function refresh() {
            if (fetching || cancelled || document.hidden || selectedRef.current !== selected) return;
            fetching = true;
            try { await loadMessages(selected!); }
            catch (e) { if (!cancelled && selectedRef.current === selected) { setLoading(false); setError((e as Error).message); } }
            finally { fetching = false; }
        }
        void refresh();
        document.addEventListener('visibilitychange', refresh);
        const timer = pending ? window.setInterval(refresh, 3000) : undefined;
        return () => { cancelled = true; window.clearInterval(timer); document.removeEventListener('visibilitychange', refresh); };
    }, [open, selected, pending, loadMessages]);
    useEffect(() => { if (open && !history) end.current?.scrollIntoView({ block: 'nearest' }); }, [messages, sending, pending, open, history, error]);

    async function submit(event: FormEvent) {
        event.preventDefault();
        const message = text.trim();
        if (!active || !message || busy || pending || history || loading) return;
        initialized.current = true;
        revision.current++;
        setBusy(true); setError('');
        try {
            requestId.current ??= Array.from(crypto.getRandomValues(new Uint8Array(16)), byte => byte.toString(16).padStart(2, '0')).join('');
            setSending(message);
            setText('');
            const data = await request('/actions/roxy_chat_action.php', {
                message, conversation_id: selected, client_request_id: requestId.current,
            });
            setSending('');
            setMessages(previous => [...previous, { id: data.user_message_id, sender: 'user', content: message }]);
            drafts.current.delete(selected);
            setFailedMessage('');
            selectedRef.current = data.conversation_id;
            setJob(data.job_status === 'queued' ? data.job_id : undefined);
            setSelected(data.conversation_id); setPending(true); setText('');
            requestId.current = null;
            void loadList().catch(() => setError('Pesan terkirim. Riwayat belum dapat diperbarui.'));
        } catch (e) {
            setSending('');
            setText(message);
            setError((e as Error).message);
        }
        finally { setBusy(false); }
    }
    async function remove(id: number | null) {
        if (!confirm(id ? 'Hapus percakapan ini?' : 'Hapus semua percakapan Anda di unit ini?')) return;
        setBusy(true); setError('');
        try {
            await request('/ajax/roxy_conversations.php', { action: id ? 'delete' : 'delete_all', conversation_id: id });
            if (id) drafts.current.delete(id); else drafts.current.clear();
            if (!id || selectedRef.current === id) select(null);
            await loadList();
        } catch (e) { setError((e as Error).message); }
        finally { setBusy(false); }
    }
    useEffect(() => {
        if (!open || history || !active || loading || busy) return;
        const frame = requestAnimationFrame(() => composer.current?.focus({ preventScroll: true }));
        return () => cancelAnimationFrame(frame);
    }, [open, history, active, selected, loading, busy]);
    const mood = error || failedMessage || active === false ? 'alert' : sending || pending ? 'thinking' : messages.at(-1)?.expression_tag;
    if (!props.current_account || !url.startsWith('/dashboard')) return null;
    return <>
        <Button variant="ghost" size="sm" aria-label="Roxy" onClick={() => setOpen(true)}><Bot /> <span className="hidden lg:inline">Roxy</span></Button>
        <Sheet open={open} onOpenChange={setOpen}>
            <SheetContent side="right" className="flex w-full flex-col sm:max-w-lg">
                <SheetHeader>
                    <SheetTitle className="flex items-center gap-2"><Bot aria-hidden="true" /> Roxy</SheetTitle>
                    <SheetDescription aria-live="polite">{expressions.get(mood ?? '') ?? 'Siap membantu'}</SheetDescription>
                    {active && provider && <p className="text-xs text-muted-foreground">Provider aktif: {provider}</p>}
                </SheetHeader>
                <div className="flex flex-wrap gap-2 px-4">
                    <Button size="sm" variant="outline" disabled={busy} onClick={() => select(null)}><Plus /> Baru</Button>
                    <Button size="sm" variant="outline" disabled={busy} onClick={() => setHistory(!history)}><History /> Riwayat</Button>
                    {selected && <Button size="sm" variant="ghost" disabled={busy || pending} onClick={() => void remove(selected)}><Trash2 /> Hapus</Button>}
                </div>
                <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-4 py-3">
                    {history ? <>
                        <Input type="search" aria-label="Cari percakapan Roxy" placeholder="Cari percakapan…" value={query} onChange={e => setQuery(e.target.value)} />
                        {query && !visible.length && <p className="text-sm">Percakapan tidak ditemukan.</p>}
                        {visible.map(c => <Button disabled={busy} variant="ghost" type="button" key={c.id} className="h-auto min-w-0 justify-start whitespace-normal p-0 border-border block w-full rounded-lg border p-3 text-left" onClick={() => selected === c.id ? setHistory(false) : select(c.id)}>
                            <span className="block font-medium">{c.title || 'Percakapan'}</span>
                            <span className="text-muted-foreground text-xs">{c.last_message_at}</span>
                        </Button>)}
                        {!conversations.length && <p className="text-muted-foreground text-sm">Belum ada percakapan.</p>}
                        {!!conversations.length && <Button variant="destructive" disabled={busy || pending} onClick={() => void remove(null)}>Hapus semua</Button>}
                    </> : <>
                        {loading && <p role="status" className="text-sm">Memuat pesan…</p>}
                        {!loading && !sending && !messages.length && <p className="text-muted-foreground text-sm">Halo! Aku Roxy. Ada yang bisa aku bantu soal aplikasi ini atau SOP medis?</p>}
                        {messages.map(m => <div key={m.id} className={'rounded-xl p-3 text-sm ' + (m.sender === 'user' ? 'bg-muted ml-6' : 'border-border mr-6 border')}>
                            <p className="text-muted-foreground mb-1 text-xs">{m.sender === 'user' ? 'Anda' : 'Roxy'}</p>
                            <RoxyAnswer text={m.content} />
                            {m.sender === 'bot' && <RoxyAnswerActions text={m.content} source={m.answer_source} />}
                            {m.sender === "bot" && !!m.reply_to_message_id && <WidgetCorrection id={m.id} />}
                        </div>)}
                        {sending && <>
                            <div className="bg-muted ml-6 rounded-xl p-3 text-sm"><RoxyAnswer text={sending} /></div>
                            <p role="status" className="text-muted-foreground text-sm">Mengirim pesan…</p>
                        </>}
                        {failedMessage && !pending && <div role="alert" className="space-y-2 text-sm">
                            <p>{failure || 'Pesan terakhir gagal diproses.'}</p>
                            <Button size="sm" variant="outline" disabled={busy || !!text} onClick={() => {
                                drafts.current.set(selected, failedMessage); setText(failedMessage); requestId.current = null;
                            }}>Gunakan kembali pertanyaan</Button>
                        </div>}
                        {pending && <p role="status" className="text-muted-foreground text-sm">{queueNotice || (position ? 'Menunggu antrean · posisi ' + position : 'Roxy sedang memproses pertanyaan…')}</p>}

                    </>}
                    {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
                    <div ref={end} />
                </div>
                {!history && <form className="border-border space-y-2 border-t p-4" onSubmit={submit}>
                    {active === null && !error && <p role="status" className="text-muted-foreground text-sm">Memuat status Roxy…</p>}
                    {active === false && <p role="status" className="text-muted-foreground text-sm">Layanan AI belum tersedia. Riwayat tetap bisa dibaca.</p>}
                    {(active === false || (active === null && error)) && <Button type="button" variant="outline" size="sm"
                        onClick={() => { setError(''); void loadList().catch(e => setError(e.message)); }}>Periksa lagi</Button>}
                    <ChatComposer ref={composer} className="max-h-40 min-h-10" rows={1} disabled={!active || busy || loading} aria-label="Pesan untuk Roxy" placeholder="Tulis pertanyaan untuk Roxy…" value={text} maxLength={4000}
                        onChange={e => { initialized.current = true; drafts.current.set(selected, e.target.value); setText(e.target.value); requestId.current = null; }} />
                    <div className="flex items-center justify-between">
                        <Link className={buttonVariants({ variant: 'link', size: 'sm' })} href={selected ? '/dashboard/roxy-chat/' + selected : '/dashboard/roxy-chat'} onClick={() => setOpen(false)}>Buka halaman Roxy</Link>
                        <Button type="submit" size="sm" disabled={!active || busy || pending || loading || !text.trim()}><Send /> Kirim</Button>
                    </div>
                </form>}
            </SheetContent>
        </Sheet>
    </>;
}

function WidgetCorrection({ id }: { id: number }) {
    const [open, setOpen] = useState(false);
    const [answer, setAnswer] = useState('');
    const [busy, setBusy] = useState(false);
    const [notice, setNotice] = useState('');
    async function submit(event: FormEvent) {
        event.preventDefault();
        if (busy || answer.trim().length < 10) return;
        setBusy(true);
        try {
            const result = await request('/actions/roxy_correction_action.php', { original_message_id: id, corrected_answer: answer.trim() });
            setNotice(result.message);
            setOpen(false);
            setAnswer('');
        } catch (error) { setNotice((error as Error).message); }
        finally { setBusy(false); }
    }
    return <>
        <Button type="button" variant="ghost" size="xs" disabled={busy} onClick={() => { setOpen(!open); setNotice(''); }}>{open ? 'Batal' : 'Koreksi jawaban'}</Button>
        {open && <form className="space-y-2" onSubmit={submit}>
            <Textarea aria-label="Usulan koreksi" placeholder="Tulis koreksi minimal 10 karakter" required minLength={10} maxLength={8000} disabled={busy} value={answer} onChange={e => setAnswer(e.target.value)} />
            <Button size="sm" type="submit" disabled={busy || answer.trim().length < 10}>Kirim untuk ditinjau</Button>
        </form>}
        {notice && <p role="status" className="text-xs">{notice}</p>}
    </>;
}
