import { useEffect } from 'react';
import { usePage } from '@inertiajs/react';
import { HospitalName, HospitalPicker } from '@/components/hospital';
import { Sidebar, SidebarContent, SidebarFooter, SidebarHeader, SidebarTrigger, useSidebar } from '@/components/ui/sidebar';

import { Logo } from './logo';
import { NavMain } from './nav-main';
import { NavWorkspace } from './nav-workspace';
import { NotificationsPopover } from './notifications-popover';
import { SearchForm } from './search-form';

export function AppSidebar() {
    const { setOpenMobile } = useSidebar();
    const { url } = usePage();
    useEffect(() => {
        setOpenMobile(false);
    }, [url, setOpenMobile]);

    return (
        <Sidebar
            collapsible="icon"
            variant="inset"
            className="bg-sidebar z-30"
        >
            {/* Header */}
            <SidebarHeader className="flex flex-row items-center justify-between in-data-[state=collapsed]:flex-col in-data-[state=collapsed]:items-start in-data-[state=collapsed]:justify-center">
                <div className="inline-flex min-h-10 items-center gap-2 px-0.5 transition-all duration-200 ease-linear">
                    <Logo />
                    <span className="flex flex-col leading-tight in-data-[state=collapsed]:hidden"><span className="text-sm font-semibold"><HospitalName /> EMS</span><span className="text-muted-foreground text-xs">Sistem Rumah Sakit</span></span>
                </div>

                <div className="inline-flex items-center gap-0.5 in-data-[state=collapsed]:flex-col">
                    <NotificationsPopover />
                    <SidebarTrigger className="opacity-60 hover:opacity-100 [&_svg]:transition-transform [&_svg]:duration-200 in-data-[state=collapsed]:[&_svg]:rotate-180" />
                </div>
            </SidebarHeader>

            <div className="in-data-[state=collapsed]:hidden"><HospitalPicker destination="dashboard" /></div>
            <div className="shrink-0 py-2">
                <SearchForm />
            </div>
            <SidebarContent className="overscroll-contain">
                <NavMain />
            </SidebarContent>

            {/* Footer */}
            <SidebarFooter>
                <NavWorkspace />
            </SidebarFooter>
        </Sidebar>
    );
}
