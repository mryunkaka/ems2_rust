import { useEffect, useRef, useState } from 'react';
import { Input } from '@/components/ui/input';

type Props = {
    kind: string;
    date?: string;
    institution?: string;
    category?: string;
    incoming?: string;
    outgoing?: string;
    enabled: boolean;
    value: string;
    onChange: (value: string) => void;
};

export function LetterCodeInput({ kind, date = '', institution = '', category = '', incoming = '', outgoing = '', enabled, value, onChange }: Props) {
    const generated = useRef('');
    const current = useRef({ value, onChange });
    current.current = { value, onChange };
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState(false);

    useEffect(() => {
        if (!enabled) return;
        const needsDate = kind !== 'incoming' && kind !== 'outgoing';
        if ((needsDate && !date) || (!institution.trim() && kind !== 'visits')) {
            if (generated.current && current.current.value === generated.current) current.current.onChange('');
            generated.current = '';
            setLoading(false);
            setError(false);
            return;
        }
        const controller = new AbortController();
        const timer = window.setTimeout(() => {
            setLoading(true);
            setError(false);
            const query = new URLSearchParams({ kind, institution: institution || 'SR' });
            if (date) query.set('date', date);
            if (category) query.set('category', category);
            if (kind === 'minutes' && incoming) query.set('incoming', incoming);
            if (kind === 'minutes' && outgoing) query.set('outgoing', outgoing);
            fetch('/dashboard/letter-code?' + query, {
                signal: controller.signal, credentials: 'same-origin', headers: { Accept: 'application/json' },
            }).then(r => {
                if (!r.ok) throw new Error('Pratinjau tidak tersedia');
                return r.json() as Promise<{ code: string }>;
            }).then(data => {
                if (!current.current.value || current.current.value === generated.current) {
                    generated.current = data.code;
                    current.current.onChange(data.code);
                }
            }).catch(() => { if (!controller.signal.aborted) setError(true); })
                .finally(() => { if (!controller.signal.aborted) setLoading(false); });
        }, 300);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [kind, date, institution, category, incoming, outgoing, enabled]);

    return <label className="grid gap-1 text-sm">Nomor Surat
        <Input value={value} placeholder="Otomatis setelah data lengkap" onChange={e => {
            generated.current = '';
            onChange(e.target.value);
        }} />
        {loading && <span className="text-muted-foreground">Memuat nomor…</span>}
        {error && <span className="text-destructive">Pratinjau belum tersedia. Nomor dapat diisi manual.</span>}
    </label>;
}
