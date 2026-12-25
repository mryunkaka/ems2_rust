import { Button } from '@/components/ui/button';
import { usePage } from '@inertiajs/react';
import { Check, LogOut, Monitor, Moon, MoreHorizontal, Settings, Sun } from 'lucide-react';
import { useEffect, useRef, useState, type FormEvent } from 'react';

import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { SidebarMenu, SidebarMenuItem } from '@/components/ui/sidebar';
import { clearSignOutLocalState } from './push-notifications';
import { useTheme } from '@/hooks/use-theme';

type Account = { photo_url?: string | null; name: string; role: string; unit: string | null };

export function NavWorkspace() {
    const { current_account: account, logout_csrf: csrf, navigation_access } = usePage<{
        current_account: Account | null;
        navigation_access?: { division?: string | null };
        logout_csrf: string | null;
    }>().props;
    const { theme, setTheme } = useTheme();
    const menu = useRef<HTMLDetailsElement>(null);
    const [signingOut, setSigningOut] = useState(false);
    const [logoutError, setLogoutError] = useState(false);

    useEffect(() => {
        function closeOutside(event: PointerEvent) {
            if (menu.current && !menu.current.contains(event.target as Node)) menu.current.open = false;
        }
        function closeOnEscape(event: KeyboardEvent) {
            if (event.key === 'Escape' && menu.current?.open) {
                menu.current.open = false;
                menu.current.querySelector('summary')?.focus();
            }
        }
        function resetOnReturn() {
            delete document.documentElement.dataset.signingOut;
            setSigningOut(false);
            setLogoutError(false);
        }
        document.addEventListener('pointerdown', closeOutside);
        document.addEventListener('keydown', closeOnEscape);
        window.addEventListener('pageshow', resetOnReturn);
        return () => {
            document.removeEventListener('pointerdown', closeOutside);
            document.removeEventListener('keydown', closeOnEscape);
            window.removeEventListener('pageshow', resetOnReturn);
        };
    }, []);

    if (!account) return null;
    const initials = account.name.replace(/^dr\.?\s+/i, '').split(/\s+/).slice(0, 2).map(part => part[0]).join('').toUpperCase();
    const itemClass = 'flex h-10 w-full justify-start items-center gap-3 rounded-lg px-3 py-2 text-left text-sm font-medium hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring';

    async function beginSignOut(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (signingOut) return;
        const form = event.currentTarget;
        document.documentElement.dataset.signingOut = 'true';
        setSigningOut(true);
        setLogoutError(false);
        await clearSignOutLocalState();
        const controller = new AbortController();
        const timeout = window.setTimeout(() => controller.abort(), 15000);
        try {
            const response = await fetch(form.action, {
                method: 'POST',
                credentials: 'same-origin',
                headers: { Accept: 'application/json' },
                body: new URLSearchParams({ _token: String(new FormData(form).get('_token') ?? '') }),
                signal: controller.signal,
            });
            if (!response.ok || response.redirected) throw new Error('Logout failed');
            const result = await response.json() as { redirect?: string };
            if (result.redirect !== '/login') throw new Error('Unexpected logout response');
            window.location.replace('/login');
        } catch {
            delete document.documentElement.dataset.signingOut;
            setSigningOut(false);
            setLogoutError(true);
        } finally {
            window.clearTimeout(timeout);
        }
    }

    return (
        <SidebarMenu>
            <SidebarMenuItem className="relative">
                <details ref={menu} className="group/account">
                    <summary
                        aria-label={`Menu akun ${account.name}`}
                        className="hover:bg-sidebar-accent flex min-h-12 w-full cursor-pointer list-none items-center gap-2 rounded-lg p-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden"
                    >
                        <Avatar className="size-8 shrink-0"><AvatarImage className="object-cover" src={account.photo_url || '/default-avatar.svg'} alt=""/><AvatarFallback>{initials}</AvatarFallback></Avatar>
                        <span className="min-w-0 flex-1 group-data-[collapsible=icon]:hidden">
                            <span className="block truncate text-sm font-medium">{signingOut ? 'Sedang keluar…' : account.name}</span>
                            <span className="text-muted-foreground block truncate text-xs">{[account.role, navigation_access?.division].filter(Boolean).join(' · ')}</span>
                        </span>
                        <MoreHorizontal className="size-4 shrink-0 group-data-[collapsible=icon]:hidden" />
                    </summary>
                    <div className="bg-popover text-popover-foreground absolute bottom-full left-0 z-50 mb-2 w-60 max-w-[calc(100vw-2rem)] rounded-xl p-1.5 shadow-lg ring-1 ring-foreground/10">
                        <p className="text-muted-foreground truncate px-3 py-2 text-xs">{account.name}{account.unit ? ' · ' + account.unit : ''}</p>
                        <a href="/dashboard/account-settings" className={itemClass}><Settings className="size-4" /> Pengaturan Akun</a>
                        {([{ label: 'Terang', value: 'light', icon: Sun }, { label: 'Gelap', value: 'dark', icon: Moon }, { label: 'Sistem', value: 'system', icon: Monitor }] as const).map(({ label, value, icon: Icon }) =>
                            <Button variant={theme === value ? "secondary" : "ghost"} aria-pressed={theme === value} key={value} type="button" className={itemClass} onClick={() => { setTheme(value); if (menu.current) menu.current.open = false; }}>
                                <Icon className="size-4" /> {label}{theme === value && <Check className="ml-auto size-4 text-primary" />}
                            </Button>)}
                        {csrf ? (
                            <form method="post" action="/auth/logout.php" onSubmit={beginSignOut} className="mt-1 border-t">
                                <input type="hidden" name="_token" value={csrf} />
                                <Button variant="ghost" type="submit" disabled={signingOut} className={`${itemClass} text-destructive`}>
                                    <LogOut className="size-4" /> {signingOut ? 'Sedang keluar…' : 'Keluar'}
                                </Button>
                                {logoutError && (
                                    <div role="alert" className="px-3 pb-2 text-sm">
                                        <p>Logout belum berhasil. Silakan coba lagi.</p>
                                        <a className="text-primary underline" href="/auth/logout.php">Buka konfirmasi logout</a>
                                    </div>
                                )}
                            </form>
                        ) : (
                            <a href="/auth/logout.php" className={`${itemClass} text-destructive`}><LogOut className="size-4" /> Keluar</a>
                        )}
                    </div>
                </details>
            </SidebarMenuItem>
        </SidebarMenu>
    );
}
