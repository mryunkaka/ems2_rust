import { useEffect, useState } from 'react';
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog';

export function IdentityPhotoPreview({ image, label = 'Foto identitas' }: { image: File; label?: string }) {
    const [url, setUrl] = useState('');
    useEffect(() => {
        const next = URL.createObjectURL(image);
        setUrl(next);
        return () => URL.revokeObjectURL(next);
    }, [image]);
    if (!url) return null;
    return <Dialog>
        <DialogTrigger type="button" className="block max-w-full cursor-zoom-in rounded-lg" aria-label={'Perbesar ' + label}>
            <img src={url} alt={'Pratinjau ' + label} className="max-h-56 max-w-full rounded-lg object-contain" />
        </DialogTrigger>
        <DialogContent className="max-h-[92dvh] overflow-auto sm:max-w-4xl">
            <DialogHeader><DialogTitle>{label}</DialogTitle></DialogHeader>
            <img src={url} alt={label + ' ukuran penuh'} className="mx-auto max-h-[72dvh] max-w-full object-contain" />
        </DialogContent>
    </Dialog>;
}
