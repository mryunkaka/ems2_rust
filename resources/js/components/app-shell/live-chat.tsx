import { RecruitmentInbox } from '@/components/recruitment-chat';
import { usePage } from '@inertiajs/react';
import { MessageCircle, Pencil, Reply, Send, Trash2, Users } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';

import { Button } from '@/components/ui/button';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { ChatComposer } from '@/components/chat-composer';
import { Input } from '@/components/ui/input';

type Message = {
    id: number; own: boolean; name: string; role: string; unit: string | null;
    message: string; reply_to_id: number | null; reply_name: string | null; reply_text: string | null;
    created_at: string; edited: boolean; public_room: boolean; applicant: boolean;
};
type Viewer = { id: number; name: string; role: string; unit: string | null; path: string };
type ChatState = { messages: Message[]; viewers: Viewer[]; applicant_viewers?: string[]; can_delete: boolean; can_recruitment_chat?: boolean };

async function requestChat(path: string, data?: object) {
    const token = document.cookie.split('; ').find(cookie => cookie.startsWith('XSRF-TOKEN='))?.slice('XSRF-TOKEN='.length);
    const response = await fetch('/dashboard/live-chat' + path, {
        method: data ? 'POST' : 'GET',
        credentials: 'same-origin',
        cache: 'no-store',
        headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest',
            ...(data ? { 'Content-Type': 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) } : {}) },
        ...(data ? { body: JSON.stringify(data) } : {}),
    });
    if (!response.ok || response.redirected) throw new Error('Permintaan Live Chat gagal.');
    return response.json();
}

export function LiveChat() {
    const { url, props } = usePage<{ current_account?: { id: number } | null }>();
    const accountId = props.current_account?.id;
    const [open, setOpen] = useState(false);
    const [tab, setTab] = useState<'chat' | 'online' | 'recruitment'>('chat');
    const [state, setState] = useState<ChatState>({ messages: [], viewers: [], can_delete: false });
    const [text, setText] = useState('');
    const [reply, setReply] = useState<Message | null>(null);
    const [edit, setEdit] = useState<Message | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const list = useRef<HTMLDivElement>(null);
    const atBottom = useRef(true);
    const fetching = useRef(false);
    const revision = useRef(0);
    const draft = useRef('');
    const recruitmentDrafts = useRef(new Map<string, string>());
    const composer = useRef<HTMLTextAreaElement>(null);
    const [search, setSearch] = useState('');
    const keyword = search.trim().toLowerCase();
    const filtered = state.messages.filter(message => [message.name, message.message, message.reply_text]
        .some(value => value?.toLowerCase().includes(keyword)));
    function beginEdit(message: Message) {
        if (!edit && !reply) draft.current = text;
        setEdit(message); setReply(null); setText(message.message);
        composer.current?.focus();
    }
    function cancelEdit() {
        if (edit || reply) setText(draft.current);
        setReply(null); setEdit(null);
        composer.current?.focus();
    }
    const path = url.split('?')[0];

    useEffect(() => {
        if (!accountId || !path.startsWith('/dashboard')) return;
        let stopped = false;
        let pending = false;
        async function heartbeat() {
            if (document.hidden || pending || stopped) return;
            pending = true;
            try { await requestChat('/presence', { path }); } catch { /* Retry on the next heartbeat. */ }
            finally { pending = false; }
        }
        void heartbeat();
        const timer = window.setInterval(heartbeat, 30_000);
        document.addEventListener('visibilitychange', heartbeat);
        return () => { stopped = true; window.clearInterval(timer); document.removeEventListener('visibilitychange', heartbeat); };
    }, [accountId, path]);

    const refresh = useCallback(async (force = false) => {
        if (!force && (fetching.current || document.hidden)) return;
        const current = ++revision.current;
        fetching.current = true;
        try {
            const next = await requestChat('') as ChatState;
            if (current !== revision.current) return;
            setState(next);
            setError('');
        } catch { if (current === revision.current) setError('Live Chat belum dapat terhubung. Coba lagi.'); }
        finally { if (current === revision.current) fetching.current = false; }
    }, []);

    useEffect(() => {
        if (!open || !accountId) return;
        void refresh();
        const timer = window.setInterval(refresh, 5000);
        const onVisible = () => void refresh();
        document.addEventListener('visibilitychange', onVisible);
        return () => { window.clearInterval(timer); document.removeEventListener('visibilitychange', onVisible); };
    }, [open, accountId, refresh]);

    useEffect(() => {
        if (atBottom.current && list.current) list.current.scrollTop = list.current.scrollHeight;
    }, [state.messages, open, tab]);

    async function submit(event: FormEvent) {
        event.preventDefault();
        if (!text.trim() || busy) return;
        setBusy(true);
        try {
            await requestChat(edit ? `/messages/${edit.id}/update` : '/messages', {
                message: text.trim(), ...(reply && !edit ? { reply_to_id: reply.id, public_room: reply.applicant } : {}),
            });
            setText(edit || reply ? draft.current : ''); setReply(null); setEdit(null); setSearch(''); atBottom.current = true;
            await refresh(true);
        } catch { setError('Pesan gagal disimpan. Silakan coba lagi.'); }
        finally { setBusy(false); }
    }

    async function remove(message: Message) {
        if (!window.confirm('Hapus pesan ini?')) return;
        try { await requestChat(`/messages/${message.id}/delete`, {}); await refresh(true); }
        catch { setError('Pesan gagal dihapus.'); }
    }

    if (!accountId || !path.startsWith('/dashboard')) return null;
    return <>
        <Button variant="ghost" size="sm" aria-label="Live Chat" onClick={() => { setTab('chat'); setOpen(true); }}>
            <MessageCircle className="size-4" /> <span className="hidden lg:inline">Live Chat</span>
        </Button>
        <Sheet open={open} onOpenChange={setOpen}>
            <SheetContent className="flex w-full flex-col gap-3 p-4 sm:max-w-md">
                <SheetHeader>
                    <SheetTitle>Live Chat</SheetTitle>
                    <SheetDescription>Pesan dan pengguna yang sedang online.</SheetDescription>
                </SheetHeader>
                <div className="flex flex-wrap gap-2">
                    <Button variant={tab === 'chat' ? 'default' : 'outline'} size="sm" onClick={() => setTab('chat')}><MessageCircle className="size-4" /> Chat</Button>
                    <Button variant={tab === 'online' ? 'default' : 'outline'} size="sm" onClick={() => setTab('online')}><Users className="size-4" /> Online · {state.viewers.length + (state.applicant_viewers?.length || 0)}</Button>
                    {state.can_recruitment_chat && <Button variant={tab === 'recruitment' ? 'default' : 'outline'} size="sm" onClick={() => setTab('recruitment')}>Recruitment</Button>}
                </div>
                {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
                {tab === 'recruitment' ? <RecruitmentInbox drafts={recruitmentDrafts.current} /> : tab === 'online' ? <div className="min-h-0 space-y-2 overflow-y-auto">
                    {state.viewers.map(viewer => <div key={viewer.id} className="border-border rounded-lg border p-3">
                        <p className="font-medium">{viewer.name}</p>
                        <p className="text-muted-foreground text-xs">{viewer.role} · {viewer.unit || '—'}</p>
                        <a className="text-primary text-xs underline" href={viewer.path}>{viewer.path}</a>
                    </div>)}
                    {state.applicant_viewers?.map((name, index) => <div key={index} className="border-border rounded-lg border p-3">
                        <p className="font-medium">{name}</p><p className="text-muted-foreground text-xs">Calon Pelamar</p>
                    </div>)}
                    {!state.viewers.length && !state.applicant_viewers?.length && <p className="text-muted-foreground text-sm">Belum ada pengguna online.</p>}
                </div> : <>
                    <Input type="search" aria-label="Cari pesan atau pengirim" placeholder="Cari pesan atau pengirim…" value={search} onChange={event => setSearch(event.target.value)} />
                    <div ref={list} className="min-h-0 flex-1 space-y-3 overflow-y-auto" onScroll={e => {
                        const el = e.currentTarget;
                        atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
                    }}>
                        {!state.messages.length && <p className="text-muted-foreground text-sm">Belum ada pesan.</p>}
                        {keyword && !!state.messages.length && !filtered.length && <p role="status" className="text-muted-foreground text-sm">Tidak ada pesan yang cocok.</p>}
                        {filtered.map(message => <article key={message.id} className="border-border rounded-xl border p-3 text-sm">
                            <p className="font-semibold">{message.name}</p>
                            <p className="text-muted-foreground text-xs">{message.role} · {message.created_at}{message.edited && ' · diedit'}{message.public_room && ' · Publik'}</p>
                            {message.reply_text && <div className="border-primary/50 my-2 border-l-2 pl-2 text-xs">
                                <p className="font-medium">{message.reply_name}</p><p className="line-clamp-3">{message.reply_text}</p>
                            </div>}
                            <p className="mt-2 whitespace-pre-wrap break-words">{message.message}</p>
                            <div className="mt-2 flex gap-1">
                                <Button size="xs" variant="ghost" disabled={busy} onClick={() => {
                                    if (!edit && !reply) draft.current = text;
                                    setText(''); setEdit(null); setReply(message); composer.current?.focus();
                                }}><Reply className="size-3" /> Balas</Button>
                                {message.own && <Button size="xs" variant="ghost" disabled={busy} onClick={() => beginEdit(message)}><Pencil className="size-3" /> Edit</Button>}
                                {state.can_delete && <Button size="xs" variant="ghost" onClick={() => void remove(message)}><Trash2 className="size-3" /> Hapus</Button>}
                            </div>
                        </article>)}
                    </div>
                    <form onSubmit={submit} className="space-y-2">
                        {(reply || edit) && <div className="border-border flex items-center justify-between gap-2 rounded-lg border p-2 text-xs">
                            <span className="min-w-0 truncate">{edit ? 'Mengedit pesan' : `Balas ${reply?.name}`}</span>
                            <Button type="button" size="xs" variant="ghost" disabled={busy} onClick={cancelEdit}>Batal</Button>
                        </div>}
                        <ChatComposer aria-label="Pesan Live Chat" ref={composer} disabled={busy} value={text} onChange={e => setText(e.target.value)} maxLength={500} placeholder="Tulis pesan..." />
                        <p className="text-muted-foreground text-xs">Enter untuk kirim · Shift+Enter untuk baris baru · {text.length}/500</p>
                        {reply?.applicant && <p className="text-muted-foreground text-xs">Balasan akan terlihat oleh pelamar ini.</p>}
                        <Button type="submit" disabled={busy || !text.trim()}><Send className="size-4" /> {edit ? 'Simpan' : 'Kirim'}</Button>
                    </form>
                </>}
            </SheetContent>
        </Sheet>
    </>;
}
