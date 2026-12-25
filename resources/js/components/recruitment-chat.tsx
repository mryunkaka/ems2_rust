import { MessageCircle, Pencil, Reply, Send, Users } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';

import { Button } from '@/components/ui/button';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Input } from '@/components/ui/input';
import { ChatComposer } from '@/components/chat-composer';

type Message = { id: number; staff?: boolean; role?: string; own: boolean; edited: boolean; name: string; message: string; created_at: string;
    reply_to_id?: number | null; reply_name?: string | null; reply_text?: string | null };
type Thread = { id: number; name: string; track: string; updated_at: string };

async function chatRequest(path: string, data?: object) {
    const token = document.cookie.split('; ').find(cookie => cookie.startsWith('XSRF-TOKEN='))?.slice('XSRF-TOKEN='.length);
    const response = await fetch(path, {
        method: data ? 'POST' : 'GET', credentials: 'same-origin', cache: 'no-store',
        headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest',
            ...(data ? { 'Content-Type': 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) } : {}) },
        ...(data ? { body: JSON.stringify(data) } : {}),
    });
    if (!response.ok || response.redirected) throw new Error('Chat tidak tersedia.');
    return response.json();
}

function Conversation({ path, updatePath, drafts, live = false }: { drafts: Map<string, string>; path: string; updatePath: (id: number) => string; live?: boolean }) {
    const [messages, setMessages] = useState<Message[]>([]);
    const [text, setText] = useState(() => drafts.get(path) ?? '');
    const [error, setError] = useState('');
    const [busy, setBusy] = useState(false);
    const [editing, setEditing] = useState<number | null>(null);
    const [reply, setReply] = useState<Message | null>(null);
    const [viewers, setViewers] = useState<string[]>([]);
    const [showViewers, setShowViewers] = useState(false);
    const list = useRef<HTMLDivElement>(null);
    const bottom = useRef(true);
    const draft = useRef('');
    const version = useRef(0);
    const refresh = useCallback(async (signal?: AbortSignal) => {
        const current = ++version.current;
        try {
            const result = await chatRequest(path) as { messages: Message[]; staff_viewers?: { name: string; role: string }[]; applicant_viewers?: string[] };
            if (!signal?.aborted && version.current === current) {
                setMessages(result.messages);
                setViewers([...(result.staff_viewers || []).map(v => `${v.name} · ${v.role}`),
                    ...(result.applicant_viewers || []).map(name => `${name} · Calon Pelamar`)]);
                setError('');
            }
        } catch { if (!signal?.aborted && version.current === current) setError('Chat belum terhubung. Coba lagi.'); }
    }, [path]);
    useEffect(() => {
        const controller = new AbortController();
        let lastPresence = 0;
        let pending = false;
        async function poll() {
            if (document.hidden || controller.signal.aborted || pending) return;
            pending = true;
            try {
                if (live && Date.now() - lastPresence >= 30000) {
                    await chatRequest(path + '/presence', {});
                    lastPresence = Date.now();
                }
                if (!controller.signal.aborted) await refresh(controller.signal);
            } catch {
                if (!controller.signal.aborted) setError('Chat belum terhubung. Coba lagi.');
            } finally {
                pending = false;
            }
        }
        void poll();
        const timer = window.setInterval(() => void poll(), 5000);
        document.addEventListener('visibilitychange', poll);
        return () => { controller.abort(); window.clearInterval(timer); document.removeEventListener('visibilitychange', poll); };
    }, [refresh, live, path]);
    useEffect(() => { if (bottom.current && list.current) list.current.scrollTop = list.current.scrollHeight; }, [messages]);
    async function submit(event: FormEvent) {
        event.preventDefault();
        if (!text.trim() || busy) return;
        setBusy(true);
        try {
            await chatRequest(editing === null ? path : updatePath(editing), {
                message: text.trim(), ...(editing === null && reply ? { reply_to_id: reply.id } : {}),
            });
            if (editing === null && !reply && drafts.get(path) === text) drafts.delete(path);
            setText(editing === null && !reply ? '' : draft.current); setEditing(null); setReply(null); bottom.current = true; await refresh();
        }
        catch { setError(editing === null ? 'Pesan gagal dikirim.' : 'Pesan gagal diperbarui.'); }
        finally { setBusy(false); }
    }
    return <>
        {live && <div>
            <Button type="button" variant="outline" size="sm" onClick={() => setShowViewers(!showViewers)}>
                <Users className="size-4" /> Online · {viewers.length}
            </Button>
            {showViewers && <div className="border-border mt-2 max-h-40 space-y-1 overflow-y-auto rounded-lg border p-2 text-sm">
                {viewers.map((viewer, index) => <p key={index}>{viewer}</p>)}
                {!viewers.length && <p className="text-muted-foreground">Belum ada pengguna online.</p>}
            </div>}
        </div>}
        <div ref={list} className="min-h-0 flex-1 space-y-3 overflow-y-auto" onScroll={e => {
            const el = e.currentTarget;
            bottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
        }}>
            {!messages.length && <p className="text-muted-foreground text-sm">Belum ada pesan.</p>}
            {messages.map(message => <article key={message.id} className="border-border rounded-xl border p-3 text-sm">
                <p className="font-semibold">{message.name} {message.staff && <span className="text-primary text-xs">· Pengelola</span>}
                    {message.role && <span className="text-muted-foreground text-xs"> · {message.role}</span>}</p>
                <p className="text-muted-foreground text-xs">{message.created_at}{message.edited && ' · diedit'}</p>
                {message.reply_to_id && <div className="border-primary/50 bg-muted mt-2 rounded-md border-l-2 px-2 py-1 text-xs">
                    <strong>{message.reply_name}</strong><p className="line-clamp-2 break-words">{message.reply_text}</p>
                </div>}
                <p className="mt-2 whitespace-pre-wrap break-words">{message.message}</p>
                <div className="flex gap-1">
                    <Button type="button" variant="ghost" size="sm" disabled={busy}
                        onClick={() => { if (editing === null && !reply) draft.current = text; setText(''); setReply(message); setEditing(null); setError(''); }}>
                        <Reply className="size-3" /> Balas
                    </Button>
                    {message.own && <Button type="button" variant="ghost" size="sm" disabled={busy}
                        onClick={() => { if (editing === null && !reply) draft.current = text; setEditing(message.id); setReply(null); setText(message.message); setError(''); }}>
                        <Pencil className="size-3" /> Edit
                    </Button>}
                </div>
            </article>)}
        </div>
        <form onSubmit={submit} className="space-y-2">
            {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
            {reply && <div className="bg-muted flex items-start justify-between gap-2 rounded-lg p-2 text-sm">
                <div className="min-w-0"><strong>Balas {reply.name}</strong><p className="line-clamp-2 break-words">{reply.message}</p></div>
                <Button type="button" variant="ghost" size="sm" disabled={busy} onClick={() => { setReply(null); setText(draft.current); }}>Batal</Button>
            </div>}
            <ChatComposer disabled={busy} aria-label="Pesan rekrutmen" value={text} onChange={e => {
                const value = e.target.value;
                if (editing === null && !reply) {
                    if (value) drafts.set(path, value); else drafts.delete(path);
                }
                setText(value);
            }} maxLength={500} placeholder="Tulis pesan..." />
            <div className="flex gap-2">
                <Button type="submit" disabled={busy || !text.trim()}><Send className="size-4" /> {editing === null ? 'Kirim' : 'Simpan edit'}</Button>
                {editing !== null && <Button type="button" variant="outline" disabled={busy}
                    onClick={() => { setEditing(null); setText(draft.current); }}>Batal</Button>}
            </div>
        </form>
    </>;
}

export function ApplicantChat({ track }: { track: string }) {
    const [open, setOpen] = useState(false);
    const drafts = useRef(new Map<string, string>());
    const [room, setRoom] = useState<'live' | 'recruitment'>(track === 'medical' ? 'live' : 'recruitment');
    const base = '/public/recruitment/' + track;
    const path = room === 'live' ? base + '/live-chat' : base + '/chat';
    return <>
        <Button className="fixed right-4 bottom-4 z-30 shadow-lg" onClick={() => setOpen(true)}><MessageCircle className="size-4" /> {track === 'medical' ? 'Live Chat' : 'Chat Recruitment'}</Button>
        <Sheet open={open} onOpenChange={setOpen}><SheetContent className="flex w-full flex-col gap-3 p-4 sm:max-w-md">
            <SheetHeader><SheetTitle>{room === 'live' ? 'Live Chat' : 'Chat Recruitment'}</SheetTitle>
                <SheetDescription>{room === 'live' ? 'Ruang percakapan bersama.' : 'Percakapan dengan pengelola rekrutmen.'}</SheetDescription></SheetHeader>
            {track === 'medical' && <div className="flex gap-2">
                <Button type="button" variant={room === 'live' ? 'default' : 'outline'} onClick={() => setRoom('live')}>Live Chat</Button>
                <Button type="button" variant={room === 'recruitment' ? 'default' : 'outline'} onClick={() => setRoom('recruitment')}>Recruitment</Button>
            </div>}
            {open && <Conversation drafts={drafts.current} key={path} path={path} live={room === 'live'}
                updatePath={id => room === 'live' ? base + '/live-chat/' + id + '/update' : base + '/chat/messages/' + id + '/update'} />}
        </SheetContent></Sheet>
    </>;
}

export function RecruitmentInbox({ drafts }: { drafts: Map<string, string> }) {
    const [query, setQuery] = useState('');
    const [threads, setThreads] = useState<Thread[]>([]);
    const visible = threads.filter(thread => [thread.name, thread.track].some(value => value.toLowerCase().includes(query.trim().toLowerCase())));
    const [selected, setSelected] = useState<number | null>(null);
    const [error, setError] = useState('');
    useEffect(() => {
        let active = true;
        async function refresh() {
            try {
                const result = await chatRequest('/dashboard/recruitment-chat') as { threads: Thread[] };
                if (active) { setThreads(result.threads); setError(''); }
            } catch { if (active) setError('Daftar chat belum tersedia.'); }
        }
        void refresh();
        const timer = window.setInterval(() => { if (!document.hidden) void refresh(); }, 5000);
        return () => { active = false; window.clearInterval(timer); };
    }, []);
    return <div className="flex min-h-0 flex-1 flex-col gap-3">
        {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
        {selected === null ? <div className="min-h-0 space-y-2 overflow-y-auto">
            <Input type="search" value={query} placeholder="Cari pelamar atau jalur…" aria-label="Cari percakapan pelamar" onChange={event => setQuery(event.target.value)} />
            {threads.length > 0 && !visible.length && <p className="text-muted-foreground text-sm">Tidak ada pelamar yang cocok.</p>}
            {!threads.length && <p className="text-muted-foreground text-sm">Belum ada percakapan pelamar.</p>}
            {visible.map(thread => <Button key={thread.id} variant="outline" className="h-auto w-full justify-start whitespace-normal p-3 text-left"
                onClick={() => setSelected(thread.id)}><span><strong>{thread.name}</strong><br />{thread.track} · {thread.updated_at}</span></Button>)}
        </div> : <>
            <Button variant="outline" size="sm" className="self-start" onClick={() => setSelected(null)}>Kembali ke daftar</Button>
            <p className="text-sm font-medium">{threads.find(thread => thread.id === selected)?.name}</p>
            <Conversation drafts={drafts} key={selected} path={'/dashboard/recruitment-chat/' + selected}
                updatePath={id => '/dashboard/recruitment-chat/messages/' + id + '/update'} />
        </>}
    </div>;
}
