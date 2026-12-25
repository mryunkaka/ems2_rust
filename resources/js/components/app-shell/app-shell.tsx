import { useEffect, type ReactNode } from 'react';
import { Link, usePage } from '@inertiajs/react';
import { cn } from 'cn';

import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from '@/components/ui/breadcrumb';
import { SidebarInset, SidebarProvider, SidebarTrigger } from '@/components/ui/sidebar';
import { IconPlaceholder } from '@/components/icon-placeholder';

import { AppSidebar } from './app-sidebar';
import { useHospital } from '../hospital';
import { currentMenu, visibleNavigation } from './data';
import { AnnouncementDialog } from './announcement-dialog';
import { CelebrationDialog } from './celebration-dialog';
import { SharedMusic } from './shared-music';
import { LiveChat } from './live-chat';
import { RoxyWidget } from './roxy-widget';
import { SessionHeartbeat } from './session-heartbeat';
import { PushNotificationSync } from './push-notifications';
import { BulletSeparator } from './bullet-separator';

export function AppShell({ children }: { children: ReactNode }) {
    const page = usePage<{ dashboard?: { weekly_unit?: string }; active_unit?: string; unit?: string; navigation_access?: { hidden: string[]; division?: string }; current_account?: { id: number; role: string; unit?: string | null } | null }>();
    const account = page.props.current_account;
    useEffect(() => {
        const link = document.querySelector<HTMLLinkElement>('link[rel~="icon"]') ?? document.head.appendChild(Object.assign(document.createElement('link'), { rel: 'icon' }));
        link.href = account?.unit === 'alta' ? '/favicon-alta.ico' : '/favicon-roxwood.ico';
    }, [account?.unit]);
    const activeUnit = page.props.dashboard?.weekly_unit ?? page.props.unit ?? page.props.active_unit ?? account?.unit;
    const widgetScope = [account?.id, activeUnit, account?.role, page.props.navigation_access?.division].join(':');
    const current = currentMenu(visibleNavigation(page.props.navigation_access?.hidden, useHospital()), page.url);
    return (
        <SidebarProvider
            defaultOpen={false}
            className={cn(
                '[--sidebar-width:260px]',
                '[--sidebar-border:transparent]',
                '[&_[data-slot=sidebar-menu-button][data-active]]:border-border/60! [&_[data-slot=sidebar-menu-button][data-active]]:border',
                '[&_[data-slot=sidebar-menu-button][data-active]]:shadow-xs! [&_[data-slot=sidebar-menu-button][data-active]]:shadow-black/5!',
                '[&_[data-slot=sidebar-menu-button][data-active]]:bg-background! [&_[data-slot=sidebar-menu-button][data-active]]:hover:bg-background! **:data-[slot=sidebar-menu-button]:hover:bg-transparent!',
                '[&_[data-slot=sidebar-menu-button][data-active]]:text-foreground [&_[data-slot=sidebar-menu-button][data-active]>svg]:text-primary [&_[data-slot=sidebar-menu-button][data-active]>svg]:opacity-100',
                '**:data-[slot=sidebar-menu-button]:text-accent-foreground/80 **:data-[slot=sidebar-menu-button]:hover:text-foreground',
                '[&_[data-collapsible=icon]_[data-slot=sidebar-menu-button][data-active]>svg]:-ml-px',
                '[&_[data-slot=sidebar-menu-button]:hover>svg]:opacity-100 [&_[data-slot=sidebar-menu-button]>svg]:opacity-60',
                '[&_[data-slot=sidebar-menu-sub-button][data-active]]:border-border/60! [&_[data-slot=sidebar-menu-sub-button][data-active]]:border',
                '[&_[data-slot=sidebar-menu-sub-button][data-active]]:shadow-xs! [&_[data-slot=sidebar-menu-sub-button][data-active]]:shadow-black/5!',
                '[&_[data-slot=sidebar-menu-sub-button][data-active]]:bg-background! [&_[data-slot=sidebar-menu-sub-button][data-active]]:hover:bg-background! **:data-[slot=sidebar-menu-sub-button]:hover:bg-transparent!',
                '[&_[data-slot=sidebar-menu-sub-button][data-active]]:text-foreground [&_[data-slot=sidebar-menu-sub-button][data-active]>svg]:text-primary [&_[data-slot=sidebar-menu-sub-button][data-active]>svg]:opacity-100',
                '**:data-[slot=sidebar-menu-sub-button]:text-accent-foreground/80 **:data-[slot=sidebar-menu-sub-button]:hover:text-foreground',
                '[&_[data-slot=sidebar-menu-sub-button]:hover>svg]:opacity-100 [&_[data-slot=sidebar-menu-sub-button]>svg]:opacity-60',
                'h-screen',
            )}
        >
            {/* Sidebar */}
            <SessionHeartbeat />
            <PushNotificationSync />
            <AnnouncementDialog />
            <CelebrationDialog />
            <AppSidebar />
            <SidebarInset className="ml-0! min-w-0 overflow-y-auto">
                <header className="flex h-12 shrink-0 items-center justify-between gap-2 pr-4 transition-[width,height] ease-linear group-has-data-[collapsible=icon]/sidebar-wrapper:h-12">
                    <div className="flex items-center gap-2 px-4">
                        <SidebarTrigger className="-ml-1 md:hidden" />
                        <Breadcrumb>
                            <BreadcrumbList>
                                <BreadcrumbItem className="hidden items-center md:flex">
                                    <BreadcrumbLink render={<Link href="/dashboard" />} className="flex items-center gap-1.5">
                                        <IconPlaceholder
                                            lucide="HouseIcon"
                                            tabler="IconHome"
                                            hugeicons="Home03Icon"
                                            phosphor="HouseIcon"
                                            remixicon="RiHome5Line"
                                            className="size-4"
                                            aria-hidden="true"
                                        />
                                        Home
                                    </BreadcrumbLink>
                                </BreadcrumbItem>
                                <BreadcrumbSeparator className="hidden items-center md:flex">
                                    <BulletSeparator />
                                </BreadcrumbSeparator>
                                <BreadcrumbItem>
                                    <BreadcrumbPage>{current?.label ?? 'Overview'}</BreadcrumbPage>
                                </BreadcrumbItem>
                            </BreadcrumbList>
                        </Breadcrumb>
                    </div>
                    <div className="flex items-center gap-1">
                        <LiveChat key={'chat-' + widgetScope} />
                        <RoxyWidget key={'roxy-' + widgetScope} />
                        <SharedMusic key={'music-' + widgetScope} />
                    </div>
                </header>
                <div id="shared-music-player-slot" className="shrink-0 empty:hidden" />
                <div className="flex flex-1 flex-col gap-4 px-4 pb-4">{children}</div>
            </SidebarInset>
        </SidebarProvider>
    );
}
