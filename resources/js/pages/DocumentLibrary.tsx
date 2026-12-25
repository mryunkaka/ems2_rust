import { Head, Link } from '@inertiajs/react';
import { FileText, Folder as FolderIcon, Search } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';

type Folder = { id: number; parent: number | null; division: string; name: string };
type File = { id: number; folder: number; title: string; extension: string | null; size_bytes: number; uploader: string | null };
type Document = { id: number; folder: number; title: string; division: string; filename: string; snippet: string | null };
type SearchResult = { id: number; title: string; breadcrumb: string; snippet: string };
type Props = { folders: Folder[]; files: File[]; docs: Document[]; q: string; folder: number | null; can_manage: boolean };
const base = '/dashboard/documents';

function highlight(snippet: string) {
    // The endpoint escapes content and adds mark tags around matches.
    const parsed = new DOMParser().parseFromString(snippet, 'text/html');
    return Array.from(parsed.body.childNodes).map((node, index) =>
        node.nodeName === 'MARK'
            ? <mark key={index} className="rounded bg-yellow-200 text-slate-900">{node.textContent}</mark>
            : node.textContent);
}

function DocumentSearch({ initial }: { initial: string }) {
    const [query, setQuery] = useState(initial);
    const [open, setOpen] = useState(false);
    const [items, setItems] = useState<SearchResult[]>([]);
    const [status, setStatus] = useState<'idle' | 'loading' | 'done' | 'error'>('idle');
    const container = useRef<HTMLDivElement>(null);
    const term = query.trim();

    useEffect(() => {
        if (!open || term.length < 2) return;
        const controller = new AbortController();
        setStatus('loading');
        const timer = window.setTimeout(async () => {
            try {
                const response = await fetch('/ajax/document_search.php?q=' + encodeURIComponent(term), {
                    signal: controller.signal, credentials: 'same-origin', headers: { Accept: 'application/json' },
                });
                if (!response.ok || response.redirected) throw new Error('Search failed');
                const data = await response.json() as { items: SearchResult[] };
                if (!controller.signal.aborted) { setItems(data.items); setStatus('done'); }
            } catch {
                if (!controller.signal.aborted) { setItems([]); setStatus('error'); }
            }
        }, 300);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [term, open]);

    useEffect(() => {
        function outside(event: PointerEvent) {
            if (!container.current?.contains(event.target as Node)) setOpen(false);
        }
        document.addEventListener('pointerdown', outside);
        return () => document.removeEventListener('pointerdown', outside);
    }, []);

    return <div ref={container} className="relative" onKeyDown={event => { if (event.key === 'Escape') setOpen(false); }}>
        <div className="relative">
            <Search className="text-muted-foreground pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2" />
            <Input value={query} maxLength={100} onChange={event => { setQuery(event.target.value); setOpen(true); }}
                onFocus={() => setOpen(true)} placeholder="Cari nama, tag, atau isi dokumen..."
                aria-label="Cari isi dokumen" className="pl-9" />
        </div>
        {open && term.length >= 2 && <div className="bg-popover text-popover-foreground absolute top-full z-20 mt-1 max-h-96 w-full overflow-y-auto rounded-xl border shadow-lg">
            {status === 'loading' && <p role="status" className="text-muted-foreground p-4 text-sm">Mencari...</p>}
            {status === 'error' && <p role="status" className="text-destructive p-4 text-sm">Gagal mencari, coba lagi.</p>}
            {status === 'done' && !items.length && <p role="status" className="text-muted-foreground p-4 text-sm">Tidak ada dokumen yang cocok.</p>}
            {status === 'done' && items.map(item => <Link key={item.id} href={base + '/' + item.id + '?q=' + encodeURIComponent(term)}
                onClick={() => setOpen(false)} className="hover:bg-muted focus:bg-muted block border-b p-3 last:border-0">
                <p className="font-medium">{item.title}</p>
                <p className="text-muted-foreground text-xs">{item.breadcrumb}</p>
                {item.snippet && <p className="mt-1 line-clamp-3 text-sm">{highlight(item.snippet)}</p>}
            </Link>)}
        </div>}
    </div>;
}

export default function DocumentLibrary({ folders, files, docs, q, folder, can_manage }: Props) {
    const divisions = [...new Set(folders.map(item => item.division))];
    function tree(parent: number | null, division: string, visited: number[] = []): ReactNode {
        if (visited.length >= 50) return null;
        return folders.filter(item => item.division === division && item.parent === parent && !visited.includes(item.id)).map(item => {
            const children = folders.filter(child => child.parent === item.id && child.division === division);
            const entries = files.filter(file => file.folder === item.id);
            const label = <Link href={base + '?folder=' + item.id} onClick={event => event.stopPropagation()}
                className={'flex min-w-0 flex-1 items-center gap-2 rounded-lg px-2 py-1.5 text-sm hover:bg-muted ' +
                    (folder === item.id && !q ? 'text-primary font-medium' : '')}>
                <FolderIcon className="text-muted-foreground size-4 shrink-0" />
                <span className="min-w-0 break-words">{item.name}</span>
                <span className="text-muted-foreground ml-auto text-xs">{entries.length}</span>
            </Link>;
            if (!children.length && !entries.length) return <div key={item.id}>{label}</div>;
            return <details key={item.id} open>
                <summary className="cursor-pointer">{label}</summary>
                <div className="border-border ml-3 border-l pl-2">
                    {tree(item.id, division, [...visited, item.id])}
                    {entries.map(file => <Link key={file.id} href={base + '/' + file.id}
                        className="hover:bg-muted flex items-start gap-2 rounded-lg px-2 py-1.5 text-sm">
                        <FileText className="text-muted-foreground mt-0.5 size-4 shrink-0" />
                        <span className="min-w-0 break-words">{file.title}</span>
                    </Link>)}
                </div>
            </details>;
        });
    }
    const selectedFiles = files.filter(file => file.folder === folder);
    const folderNames = new Map(folders.map(item => [item.id, item]));
    const path: string[] = [];
    let current = folder;
    for (let i = 0; current !== null && i < 50; i++) {
        const item = folderNames.get(current);
        if (!item) break;
        path.unshift(item.name);
        current = item.parent;
    }
    return <><Head title="Document Library" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="space-y-1"><h1 className="text-2xl font-semibold">Document Library</h1>
            {can_manage && <Link href="/dashboard/document-management" className="text-primary text-sm underline">Kelola dokumen</Link>}
            <p className="text-muted-foreground text-sm">Perpustakaan dokumen internal. Cari berdasarkan nama, tag, atau isi dokumen.</p></header>
        <DocumentSearch initial={q} />
        <div className="grid gap-4 lg:grid-cols-[minmax(200px,1fr)_minmax(0,3fr)]">
            <Card><CardContent className="max-h-[75vh] space-y-3 overflow-y-auto"><h2 className="font-semibold">Folder</h2>
                {divisions.map(division => <section key={division}>
                    <h3 className="text-muted-foreground px-2 py-1 text-xs font-semibold uppercase">{division}</h3>
                    {tree(null, division)}
                </section>)}
                {!folders.length && <p className="text-muted-foreground text-sm">Belum ada folder dokumen.</p>}
            </CardContent></Card>
            <Card><CardContent className="space-y-3">
                <h2 className="font-semibold">{q ? 'Hasil pencarian' : path.at(-1) ?? 'Perpustakaan dokumen'}</h2>
                {q ? docs.map(doc => <Link key={doc.id} href={base + '/' + doc.id + '?q=' + encodeURIComponent(q)}
                    className="hover:bg-muted block rounded-xl border p-3">{doc.title}</Link>)
                    : folder !== null ? <>
                        <p className="text-muted-foreground text-sm">{path.join(' / ')}</p>
                        <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
                            {selectedFiles.map(file => <Link key={file.id} href={base + '/' + file.id}
                                className="hover:border-primary rounded-xl border p-3">
                                <p className="flex items-start gap-2 font-medium"><FileText className="size-5 shrink-0" />{file.title}</p>
                                <p className="text-muted-foreground mt-2 text-xs">{file.extension?.toUpperCase()} · {Math.round(file.size_bytes / 1024).toLocaleString('en-US')} KB · {file.uploader || '—'}</p>
                            </Link>)}
                        </div>
                        {!selectedFiles.length && <p className="text-muted-foreground">Belum ada dokumen di folder ini.</p>}
                    </> : <p className="text-muted-foreground">Pilih folder atau gunakan pencarian di atas.</p>}
            </CardContent></Card>
        </div>
    </main></AppShell></>;
}
