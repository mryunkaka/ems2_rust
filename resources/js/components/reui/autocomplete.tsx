'use client';

import { Autocomplete as Primitive } from '@base-ui/react/autocomplete';
import { cn } from 'cn';
import { cva, type VariantProps } from 'class-variance-authority';
import { Search, UserRound, X } from 'lucide-react';

const inputVariants = cva(
    'h-9 w-full rounded-lg border border-border bg-background pr-3 pl-9 shadow-xs text-sm outline-none transition-colors placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 aria-invalid:border-destructive',
    { variants: { size: { sm: 'h-8', default: 'h-9', lg: 'h-10' } }, defaultVariants: { size: 'default' } },
);

const Autocomplete = Primitive.Root;

function AutocompleteInput({
    className,
    size = 'default',
    ...props
}: Omit<Primitive.Input.Props, 'size'> & VariantProps<typeof inputVariants>) {
    return <span className="relative block min-w-0 w-full"><Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden /><Primitive.Input data-slot="autocomplete-input" className={cn(inputVariants({ size }), className)} {...props} /></span>;
}

function AutocompleteContent({ className, children, ...props }: Primitive.Popup.Props & {
    align?: Primitive.Positioner.Props['align'];
    sideOffset?: Primitive.Positioner.Props['sideOffset'];
}) {
    const { align = 'start', sideOffset = 4, ...popupProps } = props;
    return (
        <Primitive.Portal>
            <Primitive.Positioner align={align} sideOffset={sideOffset} className="z-50 outline-none">
                <Primitive.Popup
                    data-slot="autocomplete-content"
                    className={cn('bg-popover text-popover-foreground max-h-[min(18rem,var(--available-height))] w-(--anchor-width) overflow-y-auto overscroll-contain rounded-xl border p-1 shadow-lg', className)}
                    {...popupProps}
                >
                    {children}
                </Primitive.Popup>
            </Primitive.Positioner>
        </Primitive.Portal>
    );
}

function AutocompleteList({ className, ...props }: Primitive.List.Props) {
    return <Primitive.List data-slot="autocomplete-list" className={cn('grid gap-0.5', className)} {...props} />;
}

function AutocompleteItem({ className, children, ...props }: Primitive.Item.Props) {
    return (
        <Primitive.Item
            data-slot="autocomplete-item"
            className={cn('data-highlighted:bg-primary/8 hover:bg-primary/5 flex cursor-pointer items-center gap-2.5 rounded-lg px-2 py-2 text-left text-sm leading-5 outline-none', className)}
            {...props}
        >
            <span aria-hidden className="grid size-8 shrink-0 place-items-center rounded-full bg-primary/10 text-primary"><UserRound className="size-4" /></span>
            {children}
        </Primitive.Item>
    );
}

function AutocompleteEmpty({ className, ...props }: Primitive.Empty.Props) {
    return <Primitive.Empty data-slot="autocomplete-empty" className={cn('text-muted-foreground px-3 py-2 text-center text-sm', className)} {...props} />;
}

function AutocompleteClear({ className, ...props }: Primitive.Clear.Props) {
    return (
        <Primitive.Clear className={cn('absolute top-1/2 right-3 -translate-y-1/2 text-muted-foreground hover:text-foreground', className)} {...props}>
            <X className="size-4" aria-hidden="true" />
        </Primitive.Clear>
    );
}

export { Autocomplete, AutocompleteClear, AutocompleteContent, AutocompleteEmpty, AutocompleteInput, AutocompleteItem, AutocompleteList };
