import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { Component, useEffect, type ReactNode } from 'react';

const initialPage = document.querySelector('script[data-page="app"]')?.textContent;
const hospital = initialPage && JSON.parse(initialPage).props?.hospital === 'alta' ? 'alta' : 'roxwood';
document.documentElement.dataset.hospital = hospital;

// A tab opened before a hospital change must not submit a form to the newly selected backend.
function checkHospital() {
    const selected = document.cookie.split('; ').includes('ems_hospital=alta') ? 'alta' : 'roxwood';
    if (selected === hospital) return true;
    window.location.replace(location.pathname.startsWith('/dashboard') ? '/dashboard' : '/login');
    return false;
}
window.addEventListener('pageshow', checkHospital);
window.addEventListener('focus', checkHospital);
document.addEventListener('submit', event => {
    if (!checkHospital()) {
        event.preventDefault();
        event.stopImmediatePropagation();
    }
}, true);
router.on('before', event => {
    if (!checkHospital()) return false;
    event.detail.visit.headers['X-EMS-Hospital'] = hospital;
});
const nativeFetch = window.fetch.bind(window);
window.fetch = (input, init) => {
    const target = new URL(input instanceof Request ? input.url : input, location.href);
    if (target.origin !== location.origin) return nativeFetch(input, init);
    if (!checkHospital()) return Promise.reject(new DOMException('Unit berubah', 'AbortError'));
    const headers = new Headers(init?.headers ?? (input instanceof Request ? input.headers : undefined));
    headers.set('X-EMS-Hospital', hospital);
    return nativeFetch(input, { ...init, headers });
};

function AppReady({ children }: { children: ReactNode }) {
    useEffect(() => {
        delete document.documentElement.dataset.recovery;
        document.documentElement.dataset.appReady = 'true';
        return () => { delete document.documentElement.dataset.appReady; };
    }, []);
    return children;
}

class PageRecoveryBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
    state = { failed: false };

    static getDerivedStateFromError() {
        return { failed: true };
    }

    componentDidCatch() {
        delete document.documentElement.dataset.recovery;
        document.documentElement.dataset.appReady = 'true';
    }

    render() {
        if (!this.state.failed) return this.props.children;
        return (
            <main className="bg-background text-foreground min-h-screen p-6" role="alert">
                <h1 className="text-xl font-semibold">Halaman gagal ditampilkan</h1>
                <p className="text-muted-foreground mt-2">Muat ulang halaman atau akhiri sesi Anda.</p>
                <div className="mt-4 flex flex-wrap gap-4">
                    <a className="text-primary underline" href={window.location.href}>Muat ulang</a>
                    <a className="text-primary underline" href="/auth/logout.php">Sign out</a>
                </div>
            </main>
        );
    }
}

function showRecovery() {
    delete document.documentElement.dataset.appReady;
    document.documentElement.dataset.recovery = 'failed';
}

function recoverPage() {
    showRecovery();
    window.dispatchEvent(new Event('ems:page-recovery'));
    const key = 'ems:asset-recovery';
    try {
        const last = Number(sessionStorage.getItem(key) || 0);
        if (Date.now() - last > 30_000) {
            sessionStorage.setItem(key, String(Date.now()));
            window.location.reload();
            return;
        }
    } catch {
        // Storage can be unavailable in private browsing.
    }
}

window.addEventListener('error', event => {
    if (event instanceof ErrorEvent && document.documentElement.dataset.appReady !== 'true') showRecovery();
});

window.addEventListener('unhandledrejection', event => {
    const message = String(event.reason?.message ?? event.reason ?? '');
    if (/Failed to fetch dynamically imported module|Importing a module script failed|Unable to preload/i.test(message)) {
        recoverPage();
    }
});

window.addEventListener('vite:preloadError', event => {
    event.preventDefault();
    recoverPage();
});

void createInertiaApp({
    serverHead: true,
    withApp: app => <PageRecoveryBoundary><AppReady>{app}</AppReady></PageRecoveryBoundary>,
    progress: {
        color: hospital === 'alta' ? '#07513e' : '#F53003',
    },
}).catch(recoverPage);

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
