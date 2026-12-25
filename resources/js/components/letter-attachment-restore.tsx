import { useForm } from '@inertiajs/react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';

export function LetterAttachmentRestore({ kind, id, name }: { kind: string; id: number; name: string | null }) {
    const [open, setOpen] = useState(false);
    const form = useForm({ file: null as File | null, reason: '' });
    return <>
        <Button type="button" size="sm" variant="outline" onClick={() => { form.reset(); form.clearErrors(); setOpen(true); }}>
            Pulihkan
        </Button>
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Pulihkan Lampiran</DialogTitle>
                    <DialogDescription>{name ?? 'Lampiran lama'} · Unggah berkas arsip yang telah diverifikasi.</DialogDescription>
                </DialogHeader>
                <form className="space-y-3" onSubmit={event => {
                    event.preventDefault();
                    form.post(`/dashboard/letter-attachments/${kind}/${id}/restore`, {
                        forceFormData: true, onSuccess: () => { setOpen(false); form.reset(); },
                    });
                }}>
                    <Input type="file" required accept=".pdf,.jpg,.jpeg,.png,.webp,.docx,.xlsx,.txt"
                        onChange={event => form.setData('file', event.target.files?.[0] ?? null)} />
                    <label className="grid gap-1 text-sm">Keterangan pemulihan
                        <Textarea required value={form.data.reason} onChange={event => form.setData('reason', event.target.value)} />
                    </label>
                    {Object.values(form.errors).map((error, index) => <p key={index} role="alert" className="text-destructive">{String(error)}</p>)}
                    <DialogFooter><Button type="submit" disabled={form.processing}>Simpan Pemulihan</Button></DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    </>;
}
