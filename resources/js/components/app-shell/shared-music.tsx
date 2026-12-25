import { Slider } from '@/components/ui/slider';
import { usePage } from '@inertiajs/react';
import { ListMusic, Music, Pause, Play, SkipForward, Trash2, Volume2, VolumeX } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { createPortal } from 'react-dom';

import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { SharedMusicPlayer, type MusicTrack } from './shared-music-player';

type MusicState = { queue: MusicTrack[]; track_id: number | null; started_ms: number | null; now_ms: number; can_manage: boolean };

let snapshot: { account: string; state: MusicState; offset: number; saved: number } | undefined;

async function musicRequest(path: string, data?: object) {
    const token = document.cookie.split('; ').find(c => c.startsWith('XSRF-TOKEN='))?.slice('XSRF-TOKEN='.length);
    const response = await fetch('/dashboard/shared-music' + path, {
        method: data ? 'POST' : 'GET', credentials: 'same-origin', cache: 'no-store',
        headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest',
            ...(data ? { 'Content-Type': 'application/json', ...(token ? { 'X-XSRF-TOKEN': decodeURIComponent(token) } : {}) } : {}) },
        ...(data ? { body: JSON.stringify(data) } : {}),
    });
    if (!response.ok || response.redirected) throw new Error('Permintaan musik gagal.');
    return response.json();
}

function BroadcastTime({ start, offset }: { start: number; offset: number }) {
    const [now, setNow] = useState(Date.now);
    useEffect(() => {
        const timer = setInterval(() => setNow(Date.now()), 1000);
        return () => clearInterval(timer);
    }, []);
    const elapsed = Math.max(0, Math.floor((now + offset - start) / 1000));
    return <span className="tabular-nums">{Math.floor(elapsed / 60)}:{String(elapsed % 60).padStart(2, '0')}</span>;
}

export function SharedMusic() {
    const { url, props } = usePage<{ current_account?: { id: number; unit?: string; can_manage_music: boolean } | null }>();
    const account = props.current_account?.id;
    const scope = account + ":" + props.current_account?.unit;
    const panelKey = 'shared-music-panel:' + account;
    const [guide, setGuide] = useState(false);
    const [retry, setRetry] = useState(0);
    const [playerError, setPlayerError] = useState('');
    function changePanel(next: boolean) {
        setOpen(next);
        try { sessionStorage.setItem(panelKey, next ? '1' : '0'); } catch { /* Optional preference. */ }
    }
    const dashboard = url.split('?')[0].startsWith('/dashboard');
    const [open, setOpen] = useState(false);
    const [enabled, setEnabled] = useState(false);
    const [volume, setVolume] = useState(80);
    const [query, setQuery] = useState('');
    const [offline, setOffline] = useState(false);
    const [paused, setPaused] = useState(false);
    const [state, setState] = useState<MusicState | null>(null);
    const [offset, setOffset] = useState(0);
    const [input, setInput] = useState('');
    const [error, setError] = useState('');
    const [busy, setBusy] = useState(false);
    const revision = useRef(0);
    const pending = useRef(false);
    const ending = useRef<number | null>(null);

    useEffect(() => {
        if (account) {
            const cached = snapshot?.account === scope && Date.now() - snapshot.saved < 15000 ? snapshot : null;
            setState(cached?.state ?? null);
            setOffset(cached?.offset ?? 0);
            try { setOpen(sessionStorage.getItem(panelKey) === '1'); } catch { setOpen(false); }
            try {
                const saved = localStorage.getItem('shared-music-volume:' + account);
                if (saved !== null && Number.isFinite(Number(saved))) setVolume(Math.min(100, Math.max(0, Number(saved))));
                setEnabled(localStorage.getItem('shared-music-audio:' + account) === '1');
                setPaused(localStorage.getItem('shared-music-paused:' + account) === '1');
            } catch { setEnabled(false); setPaused(false); }
        }
    }, [account, scope]);

    function toggleAudio() {
        const next = !enabled;
        setEnabled(next);
        setPaused(false);
        try {
            localStorage.setItem('shared-music-audio:' + account, next ? '1' : '0');
            localStorage.setItem('shared-music-paused:' + account, '0');
        } catch { /* Storage may be unavailable. */ }
    }

    function togglePause() {
        const next = !paused;
        setPaused(next);
        try { localStorage.setItem('shared-music-paused:' + account, next ? '1' : '0'); } catch { /* Storage may be unavailable. */ }
    }

    const refresh = useCallback(async (force = false) => {
        if (!force && (pending.current || document.hidden)) return;
        const current = ++revision.current;
        pending.current = true;
        const before = Date.now();
        try {
            const result = await musicRequest('') as MusicState;
            if (current !== revision.current) return;
            setOffline(false);
            const clockOffset = result.now_ms - (before + Date.now()) / 2;
            if (account) snapshot = { account: scope, state: result, offset: clockOffset, saved: Date.now() };
            setOffset(clockOffset);
            setState(result);
        } catch { if (current === revision.current) setOffline(true); }
        finally { if (current === revision.current) pending.current = false; }
    }, [account, scope]);

    useEffect(() => {
        if (!account || !dashboard) return;
        void refresh();
        const timer = window.setInterval(refresh, open || enabled ? 5000 : 15000);
        const onVisible = () => void refresh();
        document.addEventListener('visibilitychange', onVisible);
        return () => { revision.current++; pending.current = false; window.clearInterval(timer); document.removeEventListener('visibilitychange', onVisible); };
    }, [account, dashboard, open, enabled, refresh]);

    async function action(path: string, data: object = {}) {
        if (busy) return;
        setBusy(true); setError('');
        try { await musicRequest(path, data); await refresh(true); }
        catch { setError('Perubahan gagal. Periksa tautan atau coba lagi.'); }
        finally { setBusy(false); }
    }

    async function add(event: FormEvent) {
        event.preventDefault();
        if (!input.trim() || busy) return;
        const value = input.trim();
        setBusy(true); setError('');
        try { await musicRequest('/queue', { url: value }); setInput(''); await refresh(true); }
        catch { setError('Tautan gagal ditambahkan. Gunakan tautan HTTPS yang valid.'); }
        finally { setBusy(false); }
    }

    const filtered = state?.queue.filter(item => [item.title, item.name, item.source].some(value => value.toLowerCase().includes(query.trim().toLowerCase())));
    const track = state?.queue.find(item => item.id === state.track_id);
    useEffect(() => {
        if (!open || !track || track.source === 'spotify') return;
        try {
            const key = 'shared-music-guide:' + account;
            if (!localStorage.getItem(key)) { setGuide(true); localStorage.setItem(key, '1'); }
        } catch { /* Manual guide remains available. */ }
    }, [open, track?.id, account]);
    useEffect(() => { setRetry(0); setPlayerError(''); }, [track?.id, enabled, paused]);
    useEffect(() => {
        if (!playerError || retry >= 2 || paused || !enabled) return;
        const timer = window.setTimeout(() => { setPlayerError(''); setRetry(n => n + 1); }, 3000 * (retry + 1));
        return () => window.clearTimeout(timer);
    }, [playerError, retry, paused, enabled]);
    const ended = useCallback((duration: number) => {
        const id = state?.track_id;
        if (!id || !Number.isFinite(duration) || duration < 5 || ending.current === id) return;
        ending.current = id;
        void musicRequest(`/${id}/ended`, { duration_seconds: Math.min(86400, Math.round(duration)) })
            .then(() => refresh(true)).catch(() => setError('Gagal melanjutkan antrean.'))
            .finally(() => { ending.current = null; });
    }, [state?.track_id, refresh]);

    if (!account || !dashboard) return null;
    const playerSlot = typeof document === 'undefined' ? null : document.getElementById('shared-music-player-slot');
    return <>
        <Button variant="ghost" size="sm" aria-label="Live Music" onClick={() => changePanel(true)}>
            <Music className="size-4" /> <span className="hidden lg:inline">Live Music</span>
            {!!state?.queue.length && <span className="rounded-full bg-primary px-1.5 text-xs text-primary-foreground">{state.queue.length}</span>}
        </Button>
        {playerSlot && enabled && track && state?.started_ms && createPortal(
            <div className="px-4 pb-3">
                <div className="border-border bg-background mx-auto max-w-sm space-y-2 rounded-xl border p-2">
                    <div className="flex items-center justify-between gap-2">
                        <span className="truncate text-xs font-medium">{track.title}</span>
                        <Button variant="ghost" size="xs" onClick={toggleAudio}>Nonaktifkan audio lokal</Button>
                    </div>
                    <Button variant="outline" size="xs" onClick={togglePause}>
                        {paused ? <Play className="size-3" /> : <Pause className="size-3" />} {paused ? 'Putar lokal' : 'Jeda lokal'}
                    </Button>
                    {!paused && <SharedMusicPlayer key={track.id + "-" + retry} track={track} started={state.started_ms}
                        offset={offset} volume={volume} onEnded={ended} onError={setPlayerError} />}
                    {playerError && <p role="alert" className="text-xs">{playerError} {retry < 2 ? 'Mencoba kembali…' :
                        <Button size="xs" variant="outline" onClick={() => { setRetry(0); setPlayerError(''); }}>Coba lagi</Button>}</p>}
                </div>
            </div>, playerSlot,
        )}
        <Sheet open={open} onOpenChange={changePanel}>
            <SheetContent className="w-full gap-4 overflow-y-auto sm:max-w-md">
                <SheetHeader><SheetTitle>Live Music</SheetTitle><SheetDescription>Antrean musik bersama pengguna dashboard.</SheetDescription></SheetHeader>
                <div className="space-y-4 px-4 pb-4">
                    {offline && <div role="alert" className="space-y-2 text-sm">
                        <p>Antrean belum dapat diperbarui.</p>
                        <Button size="sm" variant="outline" onClick={() => void refresh(true)}>Hubungkan ulang</Button>
                    </div>}
                    {error && <p role="alert" className="text-destructive text-sm">{error}</p>}
                    <div className="border-border space-y-2 rounded-xl border p-3">
                        <p className="text-muted-foreground text-xs">Sedang diputar</p>
                        <p className="font-medium">{track?.title ?? 'Belum ada musik aktif'}</p>
                        {track && <p className="text-muted-foreground text-xs">Ditambahkan oleh {track.name} · {track.source}
                            {state?.started_ms && track.source !== 'spotify' && <> · Waktu siaran <BroadcastTime start={state.started_ms} offset={offset} /></>}
                        </p>}
                        {enabled && track && ['audio', 'youtube'].includes(track.source) && <div className="space-y-3 py-2">
                            <p className="text-sm">Volume perangkat · {volume}%</p>
                            <Slider thumbLabel="Volume perangkat" value={[volume]} onValueChange={value => {
                                const level = typeof value === 'number' ? value : value[0];
                                if (level == null) return;
                                setVolume(level);
                                try { localStorage.setItem('shared-music-volume:' + account, String(level)); } catch { /* Session only. */ }
                            }} />
                        </div>}
                        {enabled && track?.source === 'spotify' && <p className="text-muted-foreground text-xs">Tutup panel dan tekan Putar pada pemutar Spotify. Posisi pemutaran mengikuti perangkat.</p>}
                        <Button variant="outline" size="sm" onClick={toggleAudio}>
                            {enabled ? <Volume2 className="size-4" /> : <VolumeX className="size-4" />} {enabled ? 'Nonaktifkan audio lokal' : 'Aktifkan audio lokal'}
                        </Button>
                        {enabled && track && <Button variant="outline" size="sm" onClick={togglePause}>
                            {paused ? <Play className="size-4" /> : <Pause className="size-4" />} {paused ? 'Putar lokal' : 'Jeda lokal'}
                        </Button>}
                        {state?.can_manage && track && <Button variant="outline" size="sm" disabled={busy} onClick={() => void action(`/${track.id}/skip`)}>
                            <SkipForward className="size-4" /> Lewati
                        </Button>}
                    </div>
                    <details open={guide} onToggle={e => setGuide(e.currentTarget.open)} className="text-muted-foreground text-sm">
                        <summary className="cursor-pointer font-medium">Cara menggunakan Live Music</summary>
                        <p className="mt-2">Aktifkan audio untuk mendengarkan di perangkat ini. Jeda lokal tidak menghentikan siaran pengguna lain. Saat dilanjutkan, audio langsung dan YouTube mengikuti waktu siaran.</p>
                        <p className="mt-2">Tautan referensi dibuka terpisah. Hanya pengelola yang dapat mengubah lagu aktif atau menghapus antrean.</p>
                    </details>
                    <form onSubmit={add} className="space-y-2">
                        <label className="grid gap-1 text-sm">Tautan musik
                            <Input type="url" disabled={busy} required maxLength={2000} placeholder="https://..." value={input} onChange={e => setInput(e.target.value)} />
                        </label>
                        <p className="text-muted-foreground text-xs">YouTube, Spotify, audio langsung, atau tautan referensi.</p>
                        <Button type="submit" disabled={busy || !input.trim()}><ListMusic className="size-4" /> Tambah ke antrean</Button>
                    </form>
                    <div className="space-y-2">
                        <h3 className="font-semibold">Antrean · {state?.queue.length ?? 0}</h3>
                        {!!state?.queue.length && <Input type="search" placeholder="Cari judul atau pengirim…" aria-label="Cari antrean musik" value={query} onChange={e => setQuery(e.target.value)} />}
                        {state && !!state.queue.length && !filtered?.length && <p className="text-muted-foreground text-sm">Tidak ada lagu yang cocok.</p>}
                        {state && filtered?.map(item => <div key={item.id} className="border-border space-y-2 rounded-xl border p-3">
                            <p className="font-medium break-words">{item.title} {item.id === state.track_id && <span className="text-primary text-xs">Live</span>}</p>
                            <p className="text-muted-foreground text-xs">{item.source} · {item.name}</p>
                            <a className="text-primary block truncate text-xs underline" href={item.url} target="_blank" rel="noreferrer">{item.url}</a>
                            {state.can_manage && <div className="flex gap-2">
                                {item.source !== 'link' && <Button size="xs" variant="outline" disabled={busy} onClick={() => void action(`/${item.id}/play`)}><Play className="size-3" /> Putar</Button>}
                                <Button size="xs" variant="ghost" disabled={busy} onClick={() => { if (window.confirm('Hapus dari antrean?')) void action(`/${item.id}/delete`); }}><Trash2 className="size-3" /> Hapus</Button>
                            </div>}
                        </div>)}
                        {!state && !offline && <p role="status" className="text-muted-foreground text-sm">Memuat antrean…</p>}
                        {state && !state.queue.length && <p className="text-muted-foreground text-sm">Antrean masih kosong.</p>}
                    </div>
                </div>
            </SheetContent>
        </Sheet>
    </>;
}
