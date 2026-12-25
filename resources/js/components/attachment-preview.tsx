import { useEffect, useState } from 'react';
import { Button, buttonVariants } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';

type Preview = { success: boolean; type: 'image' | 'pdf' | 'doc'; title: string; src: string; content: string | null };

export function AttachmentPreview({ name, url }: { name: string; url: string }) {
    const [open, setOpen] = useState(false);
    const [preview, setPreview] = useState<Preview | null>(null);
    const [error, setError] = useState('');

    useEffect(() => {
        if (!open) return;
        const controller = new AbortController();
        setPreview(null);
        setError('');
        fetch(url, { signal: controller.signal, headers: { Accept: 'application/json' } })
            .then(response => {
                if (!response.ok || response.redirected) throw new Error('Lampiran tidak tersedia atau akses ditolak.');
                return response.json() as Promise<Preview>;
            })
            .then(data => {
                if (!data.success) throw new Error('Pratinjau tidak tersedia.');
                setPreview(data);
            })
            .catch((err: Error) => {
                if (!controller.signal.aborted) setError(err.message || 'Pratinjau tidak tersedia.');
            });
        return () => controller.abort();
    }, [open, url]);

    return <>
        <Button variant="link" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 text-primary text-left underline" onClick={() => setOpen(true)}>{name}</Button>
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-4xl">
                <DialogHeader>
                    <DialogTitle className="break-words">{preview?.title ?? name}</DialogTitle>
                    <DialogDescription>Pratinjau lampiran</DialogDescription>
                </DialogHeader>
                {error && <p role="alert" className="text-destructive">{error}</p>}
                {!preview && !error && <p role="status" className="text-muted-foreground">Memuat lampiran…</p>}
                {preview?.type === 'image' && <img src={preview.src} alt={preview.title} className="mx-auto max-h-[65dvh] max-w-full object-contain" />}
                {preview?.type === 'pdf' && <iframe src={preview.src} title={preview.title} className="h-[65dvh] w-full rounded-lg border" />}
                {preview?.type === 'doc' && <div className="bg-muted max-h-[60dvh] overflow-auto rounded-lg p-4">
                    <pre className="font-sans text-sm whitespace-pre-wrap break-words">{preview.content || 'Preview dokumen tidak tersedia untuk file ini.'}</pre>
                </div>}
                <DialogFooter>
                    {preview && <a className={buttonVariants({ variant: 'outline' })} href={preview.src} target="_blank" rel="noreferrer">Buka file</a>}
                    <Button onClick={() => setOpen(false)}>Tutup</Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    </>;
}
