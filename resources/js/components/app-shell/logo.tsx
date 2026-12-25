import { Stethoscope } from 'lucide-react';

import { Item, ItemMedia } from '@/components/ui/item';

export function Logo() {
    return (
        <Item className="bg-primary text-primary-foreground size-9 shrink-0 justify-center rounded-xl p-0 shadow-sm" aria-hidden="true">
            <ItemMedia variant="icon"><Stethoscope className="size-5" /></ItemMedia>
        </Item>
    );
}
