import { useState } from 'react';
import { Copy } from 'lucide-react';
import { Button } from '@/components/ui/button';
import type { ReactNode } from 'react';

function inline(text: string): ReactNode[] {
    const pattern = /@url:\s*`(https?:\/\/[^\s`<>]+)`|\[([^\]\n]+)\]\((https?:\/\/[^\s)<>]+|\/dashboard\/documents\/\d+)\)|`([^`\n]+)`|\*\*([^*\n]+)\*\*|__([^_\n]+)__|\*([^*\n]+)\*|_([^_\n]+)_/g;
    const parts: ReactNode[] = [];
    let offset = 0;
    for (const match of text.matchAll(pattern)) {
        const index = match.index;
        if (index > offset) parts.push(text.slice(offset, index));
        const [, documentUrl, label, link, code, bold, boldAlt, italic, italicAlt] = match;
        if (documentUrl || link) {
            parts.push(<a key={index} href={documentUrl || link} target="_blank" rel="noopener noreferrer" className="text-primary underline underline-offset-2">{documentUrl ? 'Buka dokumen' : label}</a>);
        } else if (code) {
            parts.push(<code key={index} className="bg-muted rounded px-1">{code}</code>);
        } else if (bold || boldAlt) {
            parts.push(<strong key={index}>{bold || boldAlt}</strong>);
        } else {
            parts.push(<em key={index}>{italic || italicAlt}</em>);
        }
        offset = index + match[0].length;
    }
    if (offset < text.length) parts.push(text.slice(offset));
    return parts;
}

export function RoxyAnswer({ text }: { text: string }) {
    const lines = text.replace(/\r\n?/g, '\n').split('\n');
    const blocks: ReactNode[] = [];
    for (let i = 0; i < lines.length; i++) {
        const line = lines[i].trim();
        if (/^---+$/.test(line)) {
            blocks.push(<hr key={i} className="my-3" />);
        } else if (/^#{1,3}\s+/.test(line)) {
            blocks.push(<h3 key={i} className="mt-3 mb-1 font-semibold">{inline(line.replace(/^#{1,3}\s+/, ''))}</h3>);
        } else if (/^(?:[-*•]|\d+[.)])\s+/.test(line)) {
            const items: ReactNode[] = [];
            const start = i;
            while (i < lines.length) {
                const item = lines[i].trim().match(/^(?:([-*•])|(\d+)[.)])\s+(.+)$/);
                if (!item) break;
                items.push(<li key={i} className="flex gap-2"><span className="shrink-0">{item[2] ? item[2] + '.' : '•'}</span><span>{inline(item[3])}</span></li>);
                i++;
            }
            i--;
            blocks.push(<ul key={start} className="my-1 space-y-1">{items}</ul>);
        } else {
            blocks.push(<div key={i} className={line ? undefined : 'h-2'}>{line ? inline(lines[i]) : null}</div>);
        }
    }
    return <div className="break-words text-sm">{blocks}</div>;
}

function sourceLabel(source: string | null) {
    if (source === 'gemini_personal') return 'Gemini pribadi';
    if (source === 'global_provider') return 'Hasil riset mendalam (provider global)';
    if (source === 'learned_correction') return 'Menggunakan jawaban koreksi yang telah disetujui manager';
    return null;
}

export function RoxyAnswerActions({ text, source }: { text: string; source?: string | null }) {
    const [feedback, setFeedback] = useState('');
    const label = sourceLabel(source ?? null);
    async function copy() {
        try {
            await navigator.clipboard.writeText(text);
            setFeedback('Jawaban disalin.');
        } catch { setFeedback('Salin teks secara manual dari jawaban di atas.'); }
    }
    return <div className="text-muted-foreground mt-2 flex flex-wrap items-center gap-2 text-xs">
        {label && <span>{label}</span>}
        <Button type="button" variant="ghost" size="xs" onClick={copy}><Copy /> Salin</Button>
        <span role="status">{feedback}</span>
    </div>;
}
