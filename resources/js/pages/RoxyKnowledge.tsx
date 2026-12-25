import { Head, router, useForm, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { AppShell } from '@/components/app-shell/app-shell';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

type Article = { id: number; category: string | null; title: string; content: string; tags: string | null; author: string | null; updated: string | null };
const empty = { category: '', title: '', content: '', tags: '' };

export default function RoxyKnowledge({ articles, edit }: { articles: Article[]; edit?: number | null }) {
    const { status } = usePage<{ status?: string }>().props;
    const selected = articles.find(article => article.id === edit);
    const [editing, setEditing] = useState<Article | 'new' | null>(selected ?? null);
    const [search, setSearch] = useState('');
    const form = useForm(selected ? { category: selected.category ?? '', title: selected.title, content: selected.content, tags: selected.tags ?? '' } : empty);
    function close() {
        setEditing(null);
        if (edit) {
            const url = new URL(window.location.href);
            url.searchParams.delete('edit');
            window.history.replaceState(window.history.state, '', url);
        }
    }
    function open(a: Article | 'new') {
        form.setData(a === 'new' ? empty : { category: a.category ?? '', title: a.title, content: a.content, tags: a.tags ?? '' });
        form.clearErrors(); setEditing(a);
    }
    const filtered = articles.filter(a => [a.title, a.category, a.tags].join(' ').toLowerCase().includes(search.toLowerCase()));
    return <><Head title="Roxy Knowledge Base" /><AppShell><main className="bg-background min-h-full space-y-5 p-3 sm:p-4 lg:p-6">
        <header className="flex flex-wrap items-center justify-between gap-3"><div><h1 className="text-2xl font-semibold">Roxy Knowledge Base</h1>
            <p className="text-muted-foreground text-sm">Kelola panduan yang digunakan Roxy untuk menjawab pertanyaan.</p></div>
            <Button onClick={() => open('new')}>Tambah Artikel</Button></header>
        {status && <p role="status" className="text-sm">{status}</p>}
        <Card><CardContent className="space-y-4"><Input className="max-w-sm" placeholder="Cari artikel..." value={search} onChange={e => setSearch(e.target.value)} />
            {filtered.map(a => <div key={a.id} className="space-y-2 rounded-xl border p-4">
                <h2 className="font-semibold">{a.title}</h2><p className="text-muted-foreground text-xs">{[a.category, a.author, a.updated].filter(Boolean).join(' · ')}</p>
                <p className="line-clamp-3 whitespace-pre-wrap text-sm">{a.content}</p>
                <div className="flex gap-2"><Button variant="outline" onClick={() => open(a)}>Edit</Button>
                    <Button variant="destructive" onClick={() => { if (confirm('Hapus artikel ini?')) router.post('/dashboard/roxy-knowledge/' + a.id + '/delete'); }}>Hapus</Button></div>
            </div>)}
            {!filtered.length && <p className="text-muted-foreground text-sm">Tidak ada artikel.</p>}
        </CardContent></Card>
        <Dialog open={!!editing} onOpenChange={o => { if (!o) close(); }}><DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader><DialogTitle>{editing === 'new' ? 'Tambah Artikel' : 'Edit Artikel'}</DialogTitle><DialogDescription>Isi panduan untuk unit Anda.</DialogDescription></DialogHeader>
            <form className="space-y-3" onSubmit={e => { e.preventDefault(); form.post(editing === 'new' ? '/dashboard/roxy-knowledge' : '/dashboard/roxy-knowledge/' + (editing as Article).id + '/update', { onSuccess: close }); }}>
                {(['title', 'category', 'tags'] as const).map((k,i) => <label key={k} className="grid gap-1 text-sm">{['Judul','Kategori','Tag'][i]}
                    <Input required={k === 'title'} value={form.data[k]} onChange={e => form.setData(k, e.target.value)} /></label>)}
                <label className="grid gap-1 text-sm">Isi Panduan<Textarea required minLength={30} rows={8} value={form.data.content} onChange={e => form.setData('content', e.target.value)} /></label>
                {Object.values(form.errors).map((e,i) => <p key={i} role="alert" className="text-destructive text-sm">{String(e)}</p>)}
                <DialogFooter><Button type="submit" disabled={form.processing}>Simpan</Button></DialogFooter>
            </form>
        </DialogContent></Dialog>
    </main></AppShell></>;
}
