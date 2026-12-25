import { useEffect, useState } from 'react';

type Theme = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'ems2-theme';

function applyTheme(theme: Theme) {
    if (typeof document === 'undefined') return;
    const prefersDark = typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches;
    const isDark = theme === 'dark' || (theme === 'system' && prefersDark);
    document.documentElement.classList.toggle('dark', isDark);
}

export function useTheme() {
    const [theme, setThemeState] = useState<Theme>(() => {
        if (typeof window === 'undefined') return 'system';
        let stored: string | null;
        try { stored = window.localStorage.getItem(STORAGE_KEY); }
        catch { return 'system'; }
        if (stored === 'light' || stored === 'dark' || stored === 'system') {
            return stored;
        }
        return 'system';
    });

    useEffect(() => {
        applyTheme(theme);
        const media = window.matchMedia('(prefers-color-scheme: dark)');
        const syncSystem = () => { if (theme === 'system') applyTheme(theme); };
        const syncTabs = (event: StorageEvent) => {
            if (event.key !== STORAGE_KEY && event.key !== null) return;
            setThemeState(event.newValue === 'light' || event.newValue === 'dark' ? event.newValue : 'system');
        };
        media.addEventListener('change', syncSystem);
        window.addEventListener('storage', syncTabs);
        return () => {
            media.removeEventListener('change', syncSystem);
            window.removeEventListener('storage', syncTabs);
        };
    }, [theme]);

    function setTheme(next: string) {
        const valid: Theme = next === 'light' || next === 'dark' || next === 'system' ? next : 'system';
        setThemeState(valid);
        if (typeof window !== 'undefined') {
            try { window.localStorage.setItem(STORAGE_KEY, valid); }
            catch { /* Keep the theme for this tab. */ }
        }
        applyTheme(valid);
    }

    return { theme, setTheme };
}
