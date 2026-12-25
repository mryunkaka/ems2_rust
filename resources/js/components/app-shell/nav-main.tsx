'use client';

import { useLayoutEffect, useRef, useState } from 'react';
import { Link, usePage } from '@inertiajs/react';
import { cn } from 'cn';

import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuGroup,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
    SidebarGroup,
    SidebarGroupContent,
    SidebarGroupLabel,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarMenuSub,
    SidebarMenuSubButton,
    SidebarMenuSubItem,
    useSidebar,
} from '@/components/ui/sidebar';
import { IconPlaceholder } from '@/components/icon-placeholder';

import { useHospital } from "../hospital";
import { currentMenu, visibleNavigation, type NavChild, type NavItem } from './data';

function NavSubItem({ child }: { child: NavChild }) {
    return (
        <SidebarMenuSubItem>
            <SidebarMenuSubButton className="h-auto min-h-7 py-1 [&>span:last-child]:whitespace-normal [&>span:last-child]:break-words" render={child.href ? <Link href={child.href} /> : <a href="#" />} isActive={child.isActive} aria-current={child.isActive ? "page" : undefined}>
                <span>{child.label}</span>
            </SidebarMenuSubButton>
        </SidebarMenuSubItem>
    );
}

function NavSubMenu({ id, children }: { id: string; children: NavChild[] }) {
    return (
        <SidebarMenuSub id={`subnav-${id}`}>
            {children.map((child) => (
                <NavSubItem key={child.id} child={child} />
            ))}
        </SidebarMenuSub>
    );
}

// ── CollapsibleNavItem ──
// Isolated component so only this item re-renders on open/close toggle.

// Collapsed (icon) rail: the inline submenu would push the next item down, so
// the children open in a side dropdown anchored to the icon button instead.
function CollapsedNavItem({ item }: { item: NavItem & { children: NavChild[] } }) {
    return (
        <SidebarMenuItem>
            {/* Sidebar */}
            <DropdownMenu>
                <DropdownMenuTrigger
                    render={<SidebarMenuButton tooltip={item.label} isActive={item.isActive} aria-label={item.label} />}
                >
                    {item.icon}
                    <span>{item.label}</span>
                </DropdownMenuTrigger>
                <DropdownMenuContent side="right" align="start" sideOffset={8} className="min-w-48">
                    <DropdownMenuGroup>
                        <DropdownMenuLabel>{item.label}</DropdownMenuLabel>
                        {item.children.map((child) => (
                            <DropdownMenuItem key={child.id} render={child.href ? <Link href={child.href} /> : <a href="#" />}>
                                {child.label}
                            </DropdownMenuItem>
                        ))}
                    </DropdownMenuGroup>
                </DropdownMenuContent>
            </DropdownMenu>
        </SidebarMenuItem>
    );
}

// Expanded rail: the submenu expands inline under its parent button.
function ExpandedNavItem({
    item,
    open,
    onToggle,
}: {
    item: NavItem & { children: NavChild[] };
    open: boolean;
    onToggle: () => void;
}) {
    return (
        <SidebarMenuItem>
            {/* Sidebar */}
            <SidebarMenuButton
                tooltip={item.label}
                isActive={item.isActive}
                onClick={onToggle}
                aria-expanded={open}
                aria-controls={`subnav-${item.id}`}
            >
                {item.icon}
                <span className="truncate">{item.label}</span>
                <IconPlaceholder
                    lucide="ChevronRightIcon"
                    tabler="IconChevronRight"
                    hugeicons="ArrowRight01Icon"
                    phosphor="CaretRightIcon"
                    remixicon="RiArrowRightSLine"
                    className={cn(
                        'ml-auto size-4 shrink-0 opacity-60 transition-transform duration-200',
                        open && 'rotate-90',
                    )}
                    aria-hidden="true"
                />
            </SidebarMenuButton>

            {open && <NavSubMenu id={item.id} children={item.children} />}
        </SidebarMenuItem>
    );
}

function LeafNavItem({ item }: { item: NavItem }) {
    return (
        <SidebarMenuItem>
            {/* Sidebar */}
            <SidebarMenuButton
                tooltip={item.label}
                isActive={item.isActive}
                aria-current={item.isActive ? "page" : undefined}
                render={item.href ? <Link href={item.href} /> : <a href="#" />}
            >
                {item.icon}
                <span>{item.label}</span>
            </SidebarMenuButton>
        </SidebarMenuItem>
    );
}

export function NavMain() {
    const { navigation_access: access } = usePage<{ navigation_access?: { hidden: string[] } }>().props;
    const { url } = usePage();
    const { state, openMobile, isMobile } = useSidebar();
    const menu = useRef<HTMLUListElement>(null);
    const visible = visibleNavigation(access?.hidden, useHospital());
    const current = currentMenu(visible, url);
    const items = visible.map(item => ({
        ...item,
        isActive: item.id === current?.id || item.children?.some(child => child.id === current?.id),
        children: item.children?.map(child => ({ ...child, isActive: child.id === current?.id })),
    }));

    const activeGroup = items.find(item => item.children && item.isActive)?.id;
    const [openGroup, setOpenGroup] = useState(activeGroup);
    useLayoutEffect(() => {
        setOpenGroup(activeGroup);
    }, [activeGroup, current?.id, state, openMobile]);

    useLayoutEffect(() => {
        const list = menu.current;
        const panel = list?.closest<HTMLElement>('[data-sidebar="content"]');
        if (!list || !panel) return;

        const container = panel.closest<HTMLElement>('[data-slot="sidebar-container"]');
        const align = () => {
            const active = list.querySelector('[aria-current="page"]') ?? list.querySelector('[data-active]');
            if (!active || !panel.clientHeight) return;
            const box = panel.getBoundingClientRect();
            const row = active.getBoundingClientRect();
            panel.scrollTop += row.top - box.top - (panel.clientHeight - row.height) / 2;
        };
        const afterResize = (event: TransitionEvent) => {
            if (event.target === container && event.propertyName === 'width') align();
        };
        const frame = requestAnimationFrame(align);
        container?.addEventListener('transitionend', afterResize);
        return () => {
            cancelAnimationFrame(frame);
            container?.removeEventListener('transitionend', afterResize);
        };
    }, [current?.id, state, openMobile, isMobile]);

    return (
        <SidebarGroup>
            {/* Sidebar */}
            <SidebarGroupLabel className="in-data-[state=collapsed]:hidden">Menu Utama</SidebarGroupLabel>
            <SidebarGroupContent>
                <SidebarMenu ref={menu}>
                    {items.map(item => {
                        if (!item.children) return <LeafNavItem key={item.id} item={item} />;
                        const group = { ...item, children: item.children };
                        if (!isMobile && state === 'collapsed') return <CollapsedNavItem key={item.id} item={group} />;
                        return (
                            <ExpandedNavItem
                                key={item.id}
                                item={group}
                                open={openGroup === item.id}
                                onToggle={() => setOpenGroup(previous => previous === item.id ? undefined : item.id)}
                            />
                        );
                    })}
                </SidebarMenu>
            </SidebarGroupContent>
        </SidebarGroup>
    );
}
