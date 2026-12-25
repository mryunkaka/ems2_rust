import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { csrfHeaders } from '@/lib/csrf';

type Celebration = {
    id: number;
    kind: 'birthday' | 'anniversary';
    name: string;
    position: string | null;
    division: string | null;
    years: number;
    date: string;
    zodiac: string | null;
    greeting: string | null;
    status: string | null;
    image_url?: string | null;
};
type Celebrations = { date_key: string; year: number; items: Celebration[] };

export function CelebrationDialog() {
    const { celebrations, current_account, active_announcements } = usePage<{
        celebrations?: Celebrations | null;
        current_account?: { id: number } | null;
        active_announcements?: unknown[];
    }>().props;
    const [data, setData] = useState(celebrations);
    const [announcementsDone, setAnnouncementsDone] = useState(!active_announcements?.length);
    const [dismissed, setDismissed] = useState<string[]>([]);
    const [errors, setErrors] = useState<number[]>([]);
    const attempted = useRef(new Set<number>());
    const audio = useRef<AudioContext | null>(null);
    useEffect(() => () => { void audio.current?.close(); }, []);
    const account = current_account?.id;
    const date = data?.date_key;

    useEffect(() => { setData(celebrations); }, [celebrations]);
    useEffect(() => {
        setAnnouncementsDone(!active_announcements?.length);
        const done = () => setAnnouncementsDone(true);
        window.addEventListener('ems-announcements-finished', done);
        return () => window.removeEventListener('ems-announcements-finished', done);
    }, [active_announcements]);

    const key = (kind: Celebration['kind']) => `ems-celebration:${account}:${date}:${kind}`;
    function seen(kind: Celebration['kind']) {
        if (dismissed.includes(key(kind))) return true;
        try { return !!window.localStorage.getItem(key(kind)); } catch { return false; }
    }
    const birthday = data?.items.filter(item => item.kind === 'birthday') ?? [];
    const anniversaries = data?.items.filter(item => item.kind === 'anniversary') ?? [];
    const kind = !account || !date || !announcementsDone ? null
        : birthday.length && !seen('birthday') ? 'birthday'
        : anniversaries.length && !seen('anniversary') ? 'anniversary' : null;

    async function generate(id: number) {
        attempted.current.add(id);
        setErrors(previous => previous.filter(value => value !== id));
        try {
            const response = await fetch(`/celebrations/anniversaries/${id}`, {
                method: 'POST', credentials: 'same-origin',
                headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest', ...csrfHeaders() },
            });
            if (!response.ok) throw new Error('Gagal');
            const refreshed = await fetch('/celebrations', { credentials: 'same-origin', cache: 'no-store', headers: { Accept: 'application/json' } });
            if (refreshed.ok) setData(await refreshed.json() as Celebrations);
        } catch {
            setErrors(previous => [...previous, id]);
        }
    }

    useEffect(() => {
        if (kind !== 'anniversary') return;
        for (const item of anniversaries) {
            if (!item.greeting && !item.status && !attempted.current.has(item.id)) void generate(item.id);
        }
    // The server changes item status as queued work progresses.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [kind, data]);

    useEffect(() => {
        if (kind !== 'anniversary' || !anniversaries.some(item => item.status === 'queued' || item.status === 'running')) return;
        const timer = window.setInterval(async () => {
            try {
                const response = await fetch('/celebrations', { credentials: 'same-origin', cache: 'no-store', headers: { Accept: 'application/json' } });
                if (response.ok) setData(await response.json() as Celebrations);
            } catch { /* Retry on the next interval. */ }
        }, 5000);
        return () => window.clearInterval(timer);
    }, [kind, anniversaries]);

    function playSound() {
        if (audio.current) { void audio.current.close(); audio.current = null; }
        if (typeof AudioContext === 'undefined') return;
        const context = new AudioContext();
        audio.current = context;
        const scale = [0, 2, 4, 7, 9, 12, 14, 16];
        const seed = (anniversaries[0]?.id ?? 1) + (data?.year ?? 0);
        for (let i = 0; i < 16; i++) {
            const oscillator = context.createOscillator();
            const gain = context.createGain();
            const start = context.currentTime + i * 0.3;
            oscillator.type = 'triangle';
            oscillator.frequency.value = 440 * Math.pow(2, scale[(seed * (i + 3) + i * i) % scale.length] / 12);
            gain.gain.setValueAtTime(0, start);
            gain.gain.linearRampToValueAtTime(0.035, start + 0.025);
            gain.gain.exponentialRampToValueAtTime(0.001, start + 0.24);
            oscillator.connect(gain); gain.connect(context.destination);
            oscillator.start(start); oscillator.stop(start + 0.25);
        }
    }

    function close() {
        if (!kind) return;
        if (audio.current) { void audio.current.close(); audio.current = null; }
        try { window.localStorage.setItem(key(kind), '1'); } catch { /* Keep dismissal in memory. */ }
        setDismissed(previous => [...previous, key(kind)]);
    }

    return <Dialog open={!!kind} onOpenChange={open => { if (!open) close(); }}>
        <DialogContent finalFocus={() => document.querySelector<HTMLElement>('[data-slot="sidebar-inset"]')} className="max-h-[90dvh] overflow-y-auto">
            <DialogHeader className="pr-8">
                <DialogTitle>{kind === 'birthday' ? 'Ulang Tahun Hari Ini' : 'Apresiasi Masa Kerja'}</DialogTitle>
                <DialogDescription>{kind === 'birthday' ? 'Rekan yang berulang tahun hari ini.' : 'Apresiasi untuk rekan yang merayakan masa kerja hari ini.'}</DialogDescription>
            </DialogHeader>
            <div className="min-w-0 space-y-3 [overflow-wrap:anywhere]">
                {(kind === 'birthday' ? birthday : anniversaries).map(item => <Card key={item.id} size="sm">
                    <CardHeader>
                    <CardTitle>{item.name} · {item.years} tahun</CardTitle>
                    <CardDescription>{[item.position?.replaceAll('_', ' '), item.division, item.date].filter(Boolean).join(' · ')}</CardDescription>
                    {item.kind === 'birthday' && item.zodiac && <CardDescription>Zodiak {item.zodiac}</CardDescription>}
                    </CardHeader>
                    {item.kind === 'anniversary' && <CardContent className="space-y-3">
                    {item.image_url && <img src={item.image_url} alt="Ilustrasi apresiasi masa kerja" className="max-h-72 w-full rounded-lg object-cover" />}
                    {item.greeting
                        ? <p className="whitespace-pre-wrap text-sm">{item.greeting}</p>
                        : <div className="text-muted-foreground text-sm">
                            {errors.includes(item.id) || item.status === 'failed'
                                ? <><p>Apresiasi belum berhasil dibuat.</p><Button size="sm" variant="outline" onClick={() => void generate(item.id)}>Coba lagi</Button></>
                                : <p>Menyiapkan apresiasi…</p>}
                        </div>}
                    </CardContent>}
                </Card>)}
            </div>
            <DialogFooter>
                {kind === 'anniversary' && <Button variant="outline" onClick={playSound}>Dengar musik</Button>}
                <Button onClick={close}>Tutup</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>;
}
