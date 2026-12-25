import type { ReactNode } from 'react';

import { Frame, FramePanel } from '@/components/reui/frame';
import { Item, ItemMedia } from '@/components/ui/item';

export function PageHeading({ icon, organization, title, description, actions }: {
    icon: ReactNode;
    organization: string;
    title: string;
    description: string;
    actions?: ReactNode;
}) {
    return (
        <Frame className="overflow-hidden">
            <FramePanel className="flex flex-wrap items-center justify-between gap-4 bg-gradient-to-r from-primary/5 to-transparent">
                <div className="flex min-w-0 items-start gap-3 sm:gap-4">
                    <Item className="bg-primary text-primary-foreground size-11 shrink-0 justify-center rounded-2xl border-0 p-0 shadow-sm sm:size-12">
                        <ItemMedia variant="icon">{icon}</ItemMedia>
                    </Item>
                    <div className="min-w-0 space-y-1">
                        <p className="text-primary dark:text-foreground text-xs font-semibold tracking-wide">{organization}</p>
                        <h1 className="text-xl font-semibold tracking-tight sm:text-2xl">{title}</h1>
                        <p className="text-muted-foreground text-sm">{description}</p>
                    </div>
                </div>
                {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
            </FramePanel>
        </Frame>
    );
}
