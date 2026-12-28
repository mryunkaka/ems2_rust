import { useState } from 'react';
import { ZoomIn, ZoomOut, RotateCcw } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog';

export function MedicPortrait({ name, src, large = false }: { name: string; src?: string | null; large?: boolean }) {
    const [failed, setFailed] = useState<string>();
    const [zoom, setZoom] = useState(1);
    const initials = name
        .replace(/^dr\.?\s+/i, '')
        .split(',')[0]
        .trim()
        .split(/\s+/)
        .slice(0, 2)
        .map((word) => word[0])
        .join('')
        .toUpperCase();
    const size = large ? 'size-20 text-xl' : 'size-10 text-xs';
    if (!src || failed === src) {
        return (
            <span
                aria-hidden
                className={
                    size +
                    ' grid shrink-0 place-items-center rounded-full bg-primary/10 font-semibold text-primary dark:text-foreground'
                }
            >
                {initials}
            </span>
        );
    }
    return (
        <Dialog
            onOpenChange={(open) => {
                if (open) setZoom(1);
            }}
        >
            <DialogTrigger
                type="button"
                aria-label={'Perbesar foto ' + name}
                className={
                    size +
                    ' relative z-10 shrink-0 cursor-zoom-in rounded-full ring-1 ring-border hover:ring-primary focus-visible:ring-2'
                }
            >
                <img
                    src={src}
                    loading="lazy"
                    alt=""
                    onError={() => setFailed(src)}
                    className="size-full rounded-full object-cover"
                />
            </DialogTrigger>
            <DialogContent className="max-h-[94dvh] gap-3 overflow-auto p-4 sm:max-w-2xl">
                <DialogHeader>
                    <DialogTitle className="pr-8 break-words">{name}</DialogTitle>
                </DialogHeader>
                <div
                    className="mx-auto aspect-square w-full max-w-[62dvh] overflow-auto overscroll-contain rounded-lg bg-muted"
                    tabIndex={0}
                    aria-label="Foto medis, gulir untuk menggeser setelah diperbesar"
                >
                    <img
                        src={src}
                        alt={'Foto ' + name}
                        className="max-w-none object-contain"
                        style={{ width: zoom * 100 + '%', height: zoom * 100 + '%' }}
                    />
                </div>
                <div className="flex items-center justify-center gap-2">
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        aria-label="Perkecil"
                        disabled={zoom <= 1}
                        onClick={() => setZoom((z) => z - 0.5)}
                    >
                        <ZoomOut />
                    </Button>
                    <output className="w-16 text-center text-sm tabular-nums">{zoom * 100}%</output>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        aria-label="Perbesar"
                        disabled={zoom >= 4}
                        onClick={() => setZoom((z) => z + 0.5)}
                    >
                        <ZoomIn />
                    </Button>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label="Ukuran awal"
                        onClick={() => setZoom(1)}
                    >
                        <RotateCcw />
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
