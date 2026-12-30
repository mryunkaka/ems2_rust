import { MedicPortrait } from '@/components/medic-portrait';
import { Frame, FramePanel, FrameHeader } from '@/components/reui/frame';
import { needsIdChoice } from '../lib/pharmacy-choice';
import { useSearchableTable } from '@/components/table-pagination';
import { IdentityScannerForm } from '@/components/identity-scanner-form';
import { IdentityPhotoPreview } from '@/components/identity-photo-preview';
import { Table, TableHeader, TableRow, TableHead, TableBody, TableCell } from '@/components/ui/table';
import { Checkbox } from '@/components/ui/checkbox';
import { Head, Link, router, useForm, usePage } from '@inertiajs/react';
import {
    Activity,
    Camera,
    ClipboardPlus,
    Download,
    Settings2,
    Package,
    Pencil,
    Pill,
    Search,
    ScanLine,
    ShoppingCart,
    Sparkles,
    Trash2,
    Volume2,
    VolumeX,
    Wallet,
} from 'lucide-react';
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from 'react';

import { csrfHeaders } from '@/lib/csrf';
import { AppShell } from '@/components/app-shell/app-shell';
import { IdentityDetailDialog } from '@/components/identity-detail-dialog';
import { FileUploadCompact } from '@/components/examples/c-file-upload-3';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Textarea } from '@/components/ui/textarea';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

type Summary = {
    transaction_count: number;
    total_revenue: number;
    estimated_bonus: number;
    item_count: number;
};

type MedicRanking = {
    photo_url: string | null;
    medic_name: string;
    position: string;
    transaction_count: number;
    total_revenue: number;
    estimated_bonus: number;
};

type PackageSummary = {
    package_name: string;
    transaction_count: number;
    total_revenue: number;
    bandage_count: number;
    ifaks_count: number;
    painkiller_count: number;
};

type TopConsumer = {
    period: string;
    consumer_name: string;
    transaction_count: number;
    total_spent: number;
    bandage_count: number;
    ifaks_count: number;
    painkiller_count: number;
    last_transaction_at: string;
};

type PharmacyCelebration = {
    name: string;
    position: string | null;
    years: number | null;
    date: string;
};

type IdentityOcrResult = {
    citizen_id: string | null;
    name: string | null;
    first_name: string | null;
    last_name: string | null;
    dob: string | null;
    sex: string | null;
    nationality: string | null;
    raw_text: string;
    message: string;
};

type PharmacyTransaction = {
    photo_url: string | null;
    id: number;
    sale_ids: number[];
    identity_id: number | null;
    package_id: number;
    created_at: string;
    available_at_ms: number;
    consumer_name: string;
    package_name: string;
    medic_name: string;
    medic_position: string;
    price: number;
    original_price: number;
    cooperation_claimed_free: boolean;
    bandage_count: number;
    ifaks_count: number;
    painkiller_count: number;
    note: string | null;
    can_edit: boolean;
};

type PharmacyActivity = {
    photo_url: string | null;
    id: string;
    activity_type: string;
    medic_name: string;
    description: string;
    created_at: string;
};

type PharmacyEligibility = {
    eligible: boolean;
    message: string;
    mdt_status: 'found' | 'not_found' | 'unavailable' | 'auth_required' | 'not_checked' | 'blocked';
    transaction_time: string | null;
    transaction_weekday: number | null;
    package_name: string | null;
    medic_name: string | null;
    available_at_ms: number | null;
    profile_name: string | null;
    profile_gender: string | null;
    profile_birth_date: string | null;
    profile_job: string | null;
    history: { last_purchase: string | null; transaction_count: number; total_spent: number } | null;
    blacklist_note: string | null;
    cooperation: {
        institution_name: string;
        period_type: string;
        period_key: string;
        claim_scope: string;
        eligible_package_ids: number[];
        used_package_ids: number[];
    } | null;
    server_now_ms: number;
};

type PharmacyBuyerSuggestion = {
    citizen_id: string;
    patient_name: string | null;
    last_transaction_at: string;
};

type OnlineMedic = {
    has_photo: boolean;
    user_id: number;
    full_name: string;
    position: string;
    role: string;
    division: string;
    batch: number | null;
    joined_days: number;
    current_online_seconds: number;
    weekly_transactions: number;
    today_transactions: number;
    all_transactions: number;
    today_revenue: number;
    today_bonus: number;
};

type OnlineMedicsData = {
    max_online_medics: number;
    max_duty_minutes: number;
    auto_offline_minutes: number;
    cooldown_minutes: number;
    online_cooldown_until_ms: number | null;
    duty_deadline_ms: number | null;
    current_status: 'online' | 'offline';
    can_manage_settings: boolean;
    medics: OnlineMedic[];
};

type PackageOption = {
    id: number;
    name: string;
    price: number;
    bandage_qty: number;
    ifaks_qty: number;
    painkiller_qty: number;
    category: 'bundle' | 'bandage' | 'ifaks' | 'painkiller' | 'other';
};

function possibleScanCorrection(buyer: PharmacyBuyerSuggestion, scannedId: string, scannedName: string) {
    const name = buyer.patient_name?.trim().toUpperCase();
    if (!name || buyer.citizen_id.length !== scannedId.length) return false;
    const differences = [...buyer.citizen_id].filter((char, i) => char !== scannedId[i]);
    if (differences.length !== 1) return false;
    if (name === scannedName) return true;

    // Allow one extra OCR glyph only when the ID mismatch is a known lookalike.
    const fold = (id: string) => id.replace(/[IL]/g, '1').replace(/O/g, '0');
    return name.length >= 6 && scannedName.length === name.length + 1 &&
        fold(buyer.citizen_id) === fold(scannedId) &&
        [...scannedName].some((_, i) => scannedName.slice(0, i) + scannedName.slice(i + 1) === name);
}

function DailyAdvice({ citizenId }: { citizenId: string }) {
    const [open, setOpen] = useState(false);
    const [advice, setAdvice] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);

    useEffect(() => {
        const controller = new AbortController();
        const timer = window.setTimeout(async () => {
            try {
                const response = await fetch('/dashboard/pharmacy-summary/daily-advice', {
                    method: 'POST', signal: controller.signal, redirect: 'error',
                    headers: { Accept: 'application/json', 'Content-Type': 'application/json', ...csrfHeaders() },
                    body: JSON.stringify({ unit: 'roxwood', citizen_id: citizenId }),
                });
                if (!response.ok) throw Error();
                const result = await response.json();
                if (!controller.signal.aborted) {
                    setAdvice(result.advice || '');
                }
            } catch {
                if (!controller.signal.aborted) setAdvice('');
            }
        }, 350);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [citizenId, attempt]);

    return <div className="col-span-full border-t border-emerald-600/20">
        <button type="button" aria-expanded={open} aria-controls="daily-advice" onClick={() => setOpen(!open)}
            className="flex min-h-10 sm:min-h-8 items-center gap-1.5 rounded-md text-xs font-semibold text-emerald-900 hover:underline focus-visible:ring-2 dark:text-emerald-200">
            <Sparkles className="size-3.5" aria-hidden />{open ? 'Sembunyikan ramalan' : 'Lihat ramalan hari ini'}
        </button>
        <div id="daily-advice" hidden={!open} role="status" className="pb-1 text-xs leading-relaxed text-foreground">
            {open && (advice ?? 'Merangkai ramalan hari ini…')}
            {open && advice === '' && <>Ramalan belum tersedia. <button type="button" className="font-semibold underline"
                onClick={() => { setAdvice(null); setAttempt(n => n + 1); }}>Coba lagi</button></>}
        </div>
    </div>;
}

const jakartaClock = new Intl.DateTimeFormat('id-ID', {
    weekday: 'long', day: 'numeric', month: 'long', year: 'numeric',
    hour: '2-digit', minute: '2-digit', second: '2-digit', timeZone: 'Asia/Jakarta', timeZoneName: 'short',
});
const countFormat = new Intl.NumberFormat('id-ID');
const moneyFormat = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 });

function normalizeCitizenId(value: string) {
    return value.replace(/[^a-zA-Z0-9]/g, '').toUpperCase();
}

function confirmPackageLimits(packages: PackageOption[]) {
    const quantities = packages.reduce(
        (total, item) => ({
            bandage: total.bandage + item.bandage_qty,
            ifaks: total.ifaks + item.ifaks_qty,
            painkiller: total.painkiller + item.painkiller_qty,
        }),
        { bandage: 0, ifaks: 0, painkiller: 0 },
    );
    const exceeded = [
        ['Bandage', quantities.bandage, 30],
        ['IFAKS', quantities.ifaks, 10],
        ['Painkiller', quantities.painkiller, 10],
    ].filter(([, quantity, limit]) => Number(quantity) > Number(limit));
    if (!exceeded.length) return { confirmed: false };
    const details = exceeded.map(([name, quantity, limit]) => `${name} ${quantity}/${limit}`).join(', ');
    return window.confirm(`Batas harian terlampaui (${details}). Tetap simpan transaksi?`) ? { confirmed: true } : null;
}

function packagesForForm(data: { package_mode: string; package_main: number | null; package_bandage: number | null; package_ifaks: number | null; package_painkiller: number | null }, options: PackageOption[]) {
    const ids = data.package_mode === 'bundle' ? [data.package_main] : [data.package_bandage, data.package_ifaks, data.package_painkiller];
    return options.filter((item) => ids.includes(item.id));
}

function formatWait(seconds: number) {
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    const remainingSeconds = seconds % 60;
    return `${hours} jam ${minutes} menit ${remainingSeconds} detik`;
}

function formatWeekday(day: number | null) {
    return ['', 'Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu', 'Minggu'][day ?? 0] ?? 'hari tersebut';
}

const jobLabels: Record<string, string> = {
    unemployed: 'Belum bekerja', mechanic: 'Mekanik', police: 'Polisi', ambulance: 'Medis',
    ambulance2: 'Medis', government: 'Pemerintahan', doj: 'DOJ', motiongarage: 'Motion Garage',
    hpgarage: 'HP Garage', upnatom: 'Up-n-Atom', burgershot: 'Burger Shot',
};

function consumerJob(value: string | null) {
    const job = value?.trim();
    if (!job) return 'Belum tersedia';
    return Object.hasOwn(jobLabels, job.toLowerCase()) ? jobLabels[job.toLowerCase()] : job.charAt(0).toUpperCase() + job.slice(1);
}

function formatIndonesianBirthDate(value: string) {
    const [year, month, day] = value.slice(0, 10).split('-').map(Number);
    if (!year || !month || !day) return value;
    return new Intl.DateTimeFormat('id-ID', {
        day: 'numeric',
        month: 'short',
        year: 'numeric',
        timeZone: 'UTC',
    }).format(new Date(Date.UTC(year, month - 1, day)));
}

function consumerAge(value: string, nowMs: number) {
    const [birthYear, birthMonth, birthDay] = value.slice(0, 10).split('-').map(Number);
    if (!birthYear || !birthMonth || !birthDay) return null;
    const parsedBirthDate = new Date(Date.UTC(birthYear, birthMonth - 1, birthDay));
    if (
        parsedBirthDate.getUTCFullYear() !== birthYear ||
        parsedBirthDate.getUTCMonth() !== birthMonth - 1 ||
        parsedBirthDate.getUTCDate() !== birthDay
    ) return null;
    const todayParts = new Intl.DateTimeFormat('en-CA', {
        timeZone: 'Asia/Jakarta',
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
    }).formatToParts(new Date(nowMs));
    const today = Object.fromEntries(todayParts.map((part) => [part.type, Number(part.value)]));
    let age = today.year - birthYear;
    if (today.month < birthMonth || (today.month === birthMonth && today.day < birthDay)) age -= 1;
    return age >= 0 ? age : null;
}

function birthdayNotice(value: string | null, nowMs: number) {
    if (!value) return null;
    const [year, month, day] = value.slice(0, 10).split('-').map(Number);
    if (!year || !month || !day) return null;
    const todayParts = new Intl.DateTimeFormat('en-CA', {
        timeZone: 'Asia/Jakarta',
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
    }).formatToParts(new Date(nowMs));
    const todayValues = Object.fromEntries(todayParts.map((part) => [part.type, Number(part.value)]));
    const currentYear = todayValues.year;
    const todayUtc = Date.UTC(currentYear, todayValues.month - 1, todayValues.day);
    const birthdayThisYear = Date.UTC(currentYear, month - 1, day);
    const lastBirthday = birthdayThisYear <= todayUtc ? birthdayThisYear : Date.UTC(currentYear - 1, month - 1, day);
    const daysSinceBirthday = Math.floor((todayUtc - lastBirthday) / 86_400_000);
    if (daysSinceBirthday <= 2) return 'Konsumen baru saja ulang tahun.';
    const nextBirthday = birthdayThisYear > todayUtc ? birthdayThisYear : Date.UTC(currentYear + 1, month - 1, day);
    const daysUntilBirthday = Math.floor((nextBirthday - todayUtc) / 86_400_000);
    return daysUntilBirthday <= 5 ? 'Konsumen sebentar lagi ulang tahun.' : null;
}

function formatIndonesianGender(value: string | null) {
    if (!value) return '—';
    const normalized = value.trim().toLowerCase();
    if (['male', 'man', 'pria', 'laki-laki', 'laki laki'].includes(normalized)) return 'Pria';
    if (['female', 'woman', 'perempuan', 'wanita'].includes(normalized)) return 'Perempuan';
    return value;
}

export default function PharmacySummaryPage(props: Parameters<typeof PharmacySummary>[0]) {
    const account = usePage<{current_account?: {id:number}}>().props.current_account;
    return <PharmacySummary key={account?.id + ':' + props.unit} {...props} />;
}

function PharmacySummary({
    summary,
    today_summary,
    medics,
    packages,
    top_consumers,
    transactions,
    form_packages,
    activities,
    online_medics,
    search,
    from,
    to,
    range,
    server_now_ms,
    transaction_cooldown_until_ms,
    unit,
    can_choose_unit,
    can_operate_unit,
    show_all,
}: {
    summary: Summary;
    today_summary: Summary;
    medics: MedicRanking[];
    packages: PackageSummary[];
    top_consumers: TopConsumer[];
    birthdays: PharmacyCelebration[];
    work_anniversaries: PharmacyCelebration[];
    transactions: PharmacyTransaction[];
    form_packages: PackageOption[];
    activities: PharmacyActivity[];
    online_medics: OnlineMedicsData;
    search: string;
    from: string;
    to: string;
    range: string;
    server_now_ms: number;
    transaction_cooldown_until_ms: number | null;
    unit: string;
    can_choose_unit: boolean;
    can_operate_unit: boolean;
    show_all: boolean;
}) {
    const page = usePage();
    const endpoint = (path = '', query: Record<string, string> = {}) =>
        '/dashboard/pharmacy-summary' + path + '?' + new URLSearchParams({ ...query, unit }).toString();
    function unitLink(selected: string) {
        const query = new URLSearchParams(page.url.split('?')[1] ?? '');
        query.set('unit', selected);
        return '/dashboard/pharmacy-summary?' + query.toString();
    }
    const form = useForm<{
        consumer_name: string;
        package_mode: 'bundle' | 'custom';
        package_main: number | null;
        package_bandage: number | null;
        package_ifaks: number | null;
        package_painkiller: number | null;
        keterangan: string;
    }>({
        consumer_name: '',
        package_mode: 'bundle',
        package_main: null,
        package_bandage: null,
        package_ifaks: null,
        package_painkiller: null,
        keterangan: '',
    });
    const { status } = usePage<{ status?: string }>().props;
    const [visibleStatus, setVisibleStatus] = useState(status);
    const [selectedRange, setSelectedRange] = useState(range);
    const [liveOnlineMedics, setLiveOnlineMedics] = useState(online_medics);
    const [presenceStatus, setPresenceStatus] = useState(online_medics.current_status);
    const presenceRevision = useRef(0);
    const [presenceBusy, setPresenceBusy] = useState(false);
    const [presenceDialogOpen, setPresenceDialogOpen] = useState(false);
    const [targetPresenceStatus, setTargetPresenceStatus] = useState<'online' | 'offline'>('online');
    const [settingsDialogOpen, setSettingsDialogOpen] = useState(false);
    const [forcingOfflineMedic, setForcingOfflineMedic] = useState<OnlineMedic | null>(null);
    const [soundEnabled, setSoundEnabled] = useState(false);
    const [liveServerNow, setLiveServerNow] = useState(server_now_ms);
    const [dutyRetry, setDutyRetry] = useState(0);
    const [monthlyDutyLabel, setMonthlyDutyLabel] = useState('Memuat…');
    useEffect(() => {
        const controller = new AbortController();
        setMonthlyDutyLabel('Memuat…');
        fetch('/dashboard/pharmacy-summary/monthly-duty', {signal:controller.signal, credentials:'same-origin', cache:'no-store'})
            .then(response => { if (!response.ok) throw new Error('Duty unavailable'); return response.json(); })
            .then(payload => setMonthlyDutyLabel(payload.success && typeof payload.label === 'string' ? payload.label : 'Tidak tersedia'))
            .catch(() => { if (!controller.signal.aborted) setMonthlyDutyLabel('Tidak tersedia'); });
        return () => controller.abort();
    }, [dutyRetry]);
    const transactionCooldown = Math.max(0, Math.ceil(((transaction_cooldown_until_ms ?? 0) - liveServerNow) / 1000));
    const onlineCooldown = Math.max(0, Math.ceil(((liveOnlineMedics.online_cooldown_until_ms ?? 0) - liveServerNow) / 1000));
    const dutyRemaining = Math.max(0, Math.ceil(((liveOnlineMedics.duty_deadline_ms ?? 0) - liveServerNow) / 1000));
    const [dutyWarningOpen, setDutyWarningOpen] = useState(false);
    const warnedDutyDeadline = useRef<number | null>(null);
    const [eligibility, setEligibility] = useState<PharmacyEligibility | null>(null);
    const [eligibilityRetry, setEligibilityRetry] = useState(0);
    const [eligibilityChecking, setEligibilityChecking] = useState(false);
    const [eligibilityCheckError, setEligibilityCheckError] = useState(false);
    const [buyerSuggestions, setBuyerSuggestions] = useState<PharmacyBuyerSuggestion[]>([]);
    const [suggestionsLoading, setSuggestionsLoading] = useState(false);
    const [suggestionSelected, setSuggestionSelected] = useState(false);
    const [editingTransaction, setEditingTransaction] = useState<PharmacyTransaction | null>(null);
    const [deletingTransaction, setDeletingTransaction] = useState<PharmacyTransaction | null>(null);
    const transactionOrder = new Map(transactions.map((t,index)=>[t.id,-index]));
    const salesTable = useSearchableTable(transactions, {
        'Waktu Transaksi (WIB)': t => transactionOrder.get(t.id),
        'Nama Pasien': t => t.consumer_name, Paket: t => t.package_name, 'Dilayani Oleh': t => t.medic_name,
        'Riset Berikutnya': t => t.available_at_ms, Jabatan: t => t.medic_position,
        Bandage: t => t.bandage_count, IFAKS: t => t.ifaks_count, Painkiller: t => t.painkiller_count,
        Harga: t => t.price, 'Bonus (40%)': t => Math.floor(t.price*0.4), Keterangan: t => t.note,
    }, 'Cari dalam riwayat transaksi', t=>[t.created_at,moneyFormat.format(t.price),t.cooperation_claimed_free?'Gratis kerja sama':''],
    {key:'Waktu Transaksi (WIB)',descending:true});
    const salesTotals = salesTable.filtered.reduce((sum,t)=>({
        bandage:sum.bandage+t.bandage_count,ifaks:sum.ifaks+t.ifaks_count,painkiller:sum.painkiller+t.painkiller_count,
        price:sum.price+t.price,bonus:sum.bonus+Math.floor(t.price*0.4),
    }),{bandage:0,ifaks:0,painkiller:0,price:0,bonus:0});
    const [checkedIds, setSelectedTransactionIds] = useState<number[]>([]);
    const editable = salesTable.filtered.filter(t=>t.can_edit);
    const selectedSales = editable.filter(t=>checkedIds.includes(t.id));
    const selectedTransactionIds = selectedSales.map(t=>t.id);
    const selectedCount = selectedSales.reduce((sum,t)=>sum+Math.max(1,t.sale_ids.length),0);
    const [bulkDeleteOpen, setBulkDeleteOpen] = useState(false);
    const [fullScanner, setFullScanner] = useState(false);
    const [identitySaving, setIdentitySaving] = useState(false);
    const [identityScanOpen, setIdentityScanOpen] = useState(false);
    const [identityId, setIdentityId] = useState<number | null>(null);
    const ocrController = useRef<AbortController | null>(null);
    useEffect(() => () => ocrController.current?.abort(), [unit]);
    function cancelOcr() {
        ocrController.current?.abort();
        ocrController.current = null;
        setIdentityOcrBusy(false);
    }
    function dismissScanner() {
        setFullScanner(false);
        cancelOcr();
        closeIdentityCamera();
        setIdentityScanOpen(false);
        setIdentityImage(null);
        setIdentityOcrError(null);
    }
    const [identityImage, setIdentityImage] = useState<File | null>(null);
    const [identityOcrResult, setIdentityOcrResult] = useState<IdentityOcrResult | null>(null);
    const [identityOcrBusy, setIdentityOcrBusy] = useState(false);
    const [identityOcrError, setIdentityOcrError] = useState<string | null>(null);
    const [identityCameraOpen, setIdentityCameraOpen] = useState(false);
    const [identityCameraStarting, setIdentityCameraStarting] = useState(false);
    const [identityCameraError, setIdentityCameraError] = useState<string | null>(null);
    const identityCameraStream = useRef<MediaStream | null>(null);
    const identityCameraVideo = useRef<HTMLVideoElement | null>(null);
    const { current_account, can_switch_hospital } = usePage<{current_account?: {id:number}; can_switch_hospital?: boolean}>().props;
    const accountId = current_account?.id;
    const canOpenMdt = accountId === 5 && can_switch_hospital && unit === 'roxwood';
    const [personal, setPersonal] = useState<{ id: string; name: string; saved?: boolean } | null>(null);
    const [reviewId, setReviewId] = useState('');
    const [queueMessage, setQueueMessage] = useState('');
    const draftKey = can_operate_unit && accountId ? 'ems:pharmacy:' + accountId + ':' + unit : null;
    const [draftReady, setDraftReady] = useState(false);
    const [restored, setRestored] = useState(false);
    const [scanLabel, setScanLabel] = useState('');
    useEffect(() => {
        if (!draftKey) return;
        try {
            const draft = JSON.parse(sessionStorage.getItem(draftKey) || 'null');
            if (!draft || !(draft.expires > Date.now()) || typeof draft.consumer_name !== 'string') {
                sessionStorage.removeItem(draftKey);
                return;
            }
            const packageId = (id: unknown, category: PackageOption['category']) =>
                form_packages.find(item => item.id === id && item.category === category)?.id ?? null;
            form.setData({
                consumer_name: draft.consumer_name.slice(0, 100),
                package_mode: draft.package_mode === 'custom' ? 'custom' : 'bundle',
                package_main: packageId(draft.package_main, 'bundle'),
                package_bandage: packageId(draft.package_bandage, 'bandage'),
                package_ifaks: packageId(draft.package_ifaks, 'ifaks'),
                package_painkiller: packageId(draft.package_painkiller, 'painkiller'),
                keterangan: typeof draft.keterangan === 'string' ? draft.keterangan.slice(0, 500) : '',
            });
            if (draft.personal?.id === draft.consumer_name && typeof draft.personal.name === 'string') setPersonal(draft.personal);
            setSuggestionSelected(draft.selected === true && draft.consumer_name.length >= 8);
            setScanLabel(typeof draft.scan === 'string' ? draft.scan.slice(0, 150) : '');
            setRestored(true);
        } catch { /* Storage is optional for transactions. */ }
        finally { setDraftReady(true); }
    }, [draftKey]);

    useEffect(() => {
        if (!draftReady || !draftKey || document.documentElement.dataset.signingOut) return;
        const data = form.data;
        try {
            if (!data.consumer_name && !data.keterangan && !data.package_main && data.package_mode === 'bundle') {
                sessionStorage.removeItem(draftKey);
                return;
            }
            sessionStorage.setItem(draftKey, JSON.stringify({
                ...data, personal: personal?.id === data.consumer_name ? personal : null, selected: suggestionSelected, scan: scanLabel, expires: Date.now() + 3600000,
            }));
        } catch { /* The form still works when storage is blocked. */ }
    }, [draftReady, draftKey, form.data, suggestionSelected, scanLabel, personal]);

    function clearTransaction() {
        if (draftKey) {
            try { sessionStorage.removeItem(draftKey); } catch { /* Storage may be blocked. */ }
        }
        form.reset();
        setPersonal(null);
        setReviewId('');
        form.clearErrors();
        setIdentityOcrResult(null);
        setScanLabel('');
        setRestored(false);
        setSuggestionSelected(false);
        setBuyerSuggestions([]);
        setEligibility(null);
    }
    const firstActivityLoad = useRef(true);
    const lastActivityId = useRef<string | null>(null);
    const audioContext = useRef<AudioContext | null>(null);
    const statusTimer = useRef<number | null>(null);

    useEffect(() => {
        if (!identityCameraOpen || !identityCameraStream.current || !identityCameraVideo.current) return;
        const video = identityCameraVideo.current;
        video.srcObject = identityCameraStream.current;
        void video.play().catch(() => setIdentityCameraError('Kamera tidak dapat menampilkan pratinjau. Periksa izin kamera browser.'));
        return () => {
            identityCameraStream.current?.getTracks().forEach((track) => track.stop());
            identityCameraStream.current = null;
        };
    }, [identityCameraOpen]);
    const editForm = useForm({
        consumer_name: '',
        package_mode: 'bundle' as 'bundle' | 'custom',
        package_main: null as number | null,
        package_bandage: null as number | null,
        package_ifaks: null as number | null,
        package_painkiller: null as number | null,
        keterangan: '',
        reason: '',
    });
    const deleteForm = useForm({ reason: '' });
    const bulkDeleteForm = useForm({ ids: [] as number[], reason: '' });
    const settingsForm = useForm({
        max_online_medics: online_medics.max_online_medics,
        max_duty_minutes: online_medics.max_duty_minutes,
        auto_offline_minutes: online_medics.auto_offline_minutes,
        cooldown_minutes: online_medics.cooldown_minutes,
    });
    const forceOfflineForm = useForm({ reason: '' });

    function showStatus(message?: string) {
        if (statusTimer.current !== null) window.clearTimeout(statusTimer.current);
        setVisibleStatus(message);
        if (message) statusTimer.current = window.setTimeout(() => setVisibleStatus(undefined), 5000);
    }

    useEffect(() => {
        const deadline = liveOnlineMedics.duty_deadline_ms;
        if (deadline && dutyRemaining > 0 && dutyRemaining <= 300 && warnedDutyDeadline.current !== deadline) {
            warnedDutyDeadline.current = deadline;
            setDutyWarningOpen(true);
        }
        if (!deadline) setDutyWarningOpen(false);
    }, [liveOnlineMedics.duty_deadline_ms, dutyRemaining]);

    useEffect(() => {
        showStatus(status);
        return () => {
            if (statusTimer.current !== null) window.clearTimeout(statusTimer.current);
        };
    }, [status]);

    useEffect(() => {
        const handleOffline = () => {
            setPresenceStatus('offline');
            router.reload({ only: ['online_medics', 'activities'] });
        };
        window.addEventListener('ems-pharmacy-offline', handleOffline);
        return () => window.removeEventListener('ems-pharmacy-offline', handleOffline);
    }, []);

    useEffect(() => {
        setLiveOnlineMedics(online_medics);
        setPresenceStatus(online_medics.current_status);
    }, [online_medics]);

    async function startIdentityCamera() {
        setIdentityCameraError(null);
        setIdentityCameraStarting(true);
        try {
            if (!navigator.mediaDevices?.getUserMedia) {
                throw new Error('Browser ini tidak mendukung kamera langsung. Pilih foto dari perangkat.');
            }
            const stream = await navigator.mediaDevices.getUserMedia({
                audio: false,
                video: {
                    facingMode: { ideal: 'environment' },
                    width: { ideal: 1280, max: 1600 },
                    height: { ideal: 960, max: 1200 },
                },
            });
            identityCameraStream.current?.getTracks().forEach((track) => track.stop());
            identityCameraStream.current = stream;
            setIdentityCameraOpen(true);
        } catch (error) {
            setIdentityCameraError(error instanceof Error ? error.message : 'Kamera tidak dapat dibuka. Periksa izin kamera browser.');
        } finally {
            setIdentityCameraStarting(false);
        }
    }

    async function captureIdentityPhoto() {
        const video = identityCameraVideo.current;
        if (!video?.videoWidth || !video.videoHeight) {
            setIdentityCameraError('Kamera belum siap. Coba tunggu sebentar.');
            return;
        }
        const scale = Math.min(1, 1280 / video.videoWidth);
        const canvas = document.createElement('canvas');
        canvas.width = Math.round(video.videoWidth * scale);
        canvas.height = Math.round(video.videoHeight * scale);
        const context = canvas.getContext('2d', { alpha: false, willReadFrequently: false });
        if (!context) {
            setIdentityCameraError('Foto tidak dapat diproses di perangkat ini.');
            return;
        }
        context.drawImage(video, 0, 0, canvas.width, canvas.height);
        try {
            const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.72));
            if (!blob) throw new Error('Foto tidak dapat disimpan. Coba ambil ulang.');
            setIdentityImage(new File([blob], `identity-${Date.now()}.jpg`, { type: 'image/jpeg' }));
            setIdentityOcrResult(null);
            setIdentityOcrError(null);
            setIdentityCameraOpen(false);
        } catch (error) {
            setIdentityCameraError(error instanceof Error ? error.message : 'Foto tidak dapat disimpan. Coba ambil ulang.');
        } finally {
            canvas.width = 0;
            canvas.height = 0;
        }
    }

    function closeIdentityCamera() {
        identityCameraStream.current?.getTracks().forEach((track) => track.stop());
        identityCameraStream.current = null;
        setIdentityCameraOpen(false);
        setIdentityCameraError(null);
    }

    async function scanIdentity() {
        if (!identityImage || identityOcrBusy) return;
        const controller = new AbortController();
        ocrController.current = controller;
        setIdentityOcrBusy(true);
        setIdentityOcrError(null);
        setIdentityOcrResult(null);
        const payload = new FormData();
        payload.append('identity_image', identityImage);
        try {
            const response = await fetch(endpoint('/identity-ocr'), {
                signal: controller.signal,
                method: 'POST',
                body: payload,
                credentials: 'same-origin',
                headers: { Accept: 'application/json', ...csrfHeaders() },
            });
            if (!response.ok) {
                if (response.status === 419) throw new Error('Sesi aplikasi berakhir. Muat ulang halaman lalu coba kembali.');
                if (response.status === 503) throw new Error('Mesin OCR lokal sedang tidak tersedia. Hubungi administrator.');
                if (response.status === 422) throw new Error('Gambar tidak berhasil dibaca. Coba foto yang lebih jelas dan tidak terpotong.');
                throw new Error('Scan identitas gagal diproses. Coba lagi.');
            }
            const result = (await response.json()) as IdentityOcrResult;
            if (controller.signal.aborted) return;
            setIdentityOcrResult(result);
            if (result.citizen_id) {
                setScanLabel(result.name || 'Nama tidak terbaca');
                setSuggestionSelected(true);
                setBuyerSuggestions([]);
                form.setData('consumer_name', result.citizen_id);
                form.clearErrors('consumer_name');
                dismissScanner();
            }
        } catch (error) {
            if (controller.signal.aborted) return;
            setIdentityOcrError(error instanceof Error ? error.message : 'Scan identitas gagal diproses.');
        } finally {
            if (ocrController.current === controller) setIdentityOcrBusy(false);
        }
    }
    const selectedPackages =
        form.data.package_mode === 'bundle'
            ? form_packages.filter((item) => item.id === form.data.package_main && item.category === 'bundle')
            : [form.data.package_bandage, form.data.package_ifaks, form.data.package_painkiller]
                  .filter((id): id is number => id !== null)
                  .map((id) => form_packages.find((item) => item.id === id))
                  .filter((item): item is PackageOption => item !== undefined);
    const cooperation = eligibility?.cooperation;
    const transactionDiscount = selectedPackages.reduce(
        (sum, item) =>
            sum +
            (cooperation?.eligible_package_ids.includes(item.id) && !cooperation.used_package_ids.includes(item.id)
                ? item.price
                : 0),
        0,
    );
    const transactionTotal = selectedPackages.reduce((sum, item) => sum + item.price, 0) - transactionDiscount;
    const transactionItems = selectedPackages.reduce(
        (sum, item) => sum + item.bandage_qty + item.ifaks_qty + item.painkiller_qty,
        0,
    );
    const retryAvailable =
        eligibility?.available_at_ms !== null && eligibility?.available_at_ms !== undefined
            ? liveServerNow >= eligibility.available_at_ms
            : false;
    const canPurchase = eligibility?.eligible === true || retryAvailable;
    const birthdayMessage = birthdayNotice(eligibility?.profile_birth_date ?? null, liveServerNow);
    const profileAge = eligibility?.profile_birth_date
        ? consumerAge(eligibility.profile_birth_date, liveServerNow)
        : null;
    const normalizedBuyer = normalizeCitizenId(form.data.consumer_name);
    const needsReview = eligibility?.mdt_status === 'unavailable' || eligibility?.mdt_status === 'auth_required';
    const reviewAccepted = needsReview && reviewId === normalizedBuyer && normalizedBuyer.length >= 6;
    const canSubmitBuyer = reviewAccepted || (!eligibilityChecking && canPurchase);
    const offerCitizenId = normalizedBuyer !== form.data.consumer_name && /^[A-Z]{6,20}$/.test(normalizedBuyer);
    const autocompleteOpen = buyerSuggestions.length > 0 && !suggestionSelected;
    const showEligibilityState = !autocompleteOpen && !suggestionsLoading;
    const onlineLimitReached =
        presenceStatus !== 'online' &&
        liveOnlineMedics.max_online_medics > 0 &&
        liveOnlineMedics.medics.length >= liveOnlineMedics.max_online_medics;

    useEffect(() => {
        const citizenId = form.data.consumer_name.trim().toUpperCase();
        setEligibility(null);
        setEligibilityCheckError(false);
        setQueueMessage('');
        setReviewId('');
        if (suggestionsLoading || (buyerSuggestions.length > 0 && !suggestionSelected)) {
            setEligibilityChecking(false);
            return;
        }
        const validCitizenId =
            citizenId.length >= 6 && citizenId.length <= 20 && /^[A-Z0-9]+$/.test(citizenId) && /[A-Z]/.test(citizenId);
        if (!validCitizenId) {
            setEligibilityChecking(false);
            return;
        }

        const controller = new AbortController();
        setEligibilityChecking(true);
        const timeout = window.setTimeout(() => {
            fetch(endpoint('/eligibility', { citizen_id: citizenId }), {
                headers: { Accept: 'application/json' },
                credentials: 'same-origin',
                signal: controller.signal,
            })
                .then(async (response) => {
                    if (!response.ok) throw new Error('Eligibility check failed');
                    const result = (await response.json()) as PharmacyEligibility;
                    if (controller.signal.aborted) return;
                    setEligibility(result);
                    if (unit !== 'roxwood' || !can_operate_unit ||
                        !['unavailable', 'auth_required', 'not_checked'].includes(result.mdt_status)) return;
                    setQueueMessage('Mencari profil melalui MDT Roxwood…');
                    for (let attempt = 0; attempt < 28; attempt++) {
                        if (controller.signal.aborted) return;
                        const check = await fetch(endpoint('/mdt-request'), {
                            method: 'POST',
                            headers: { Accept: 'application/json', 'Content-Type': 'application/json', ...csrfHeaders() },
                            body: JSON.stringify({ unit, citizen_id: citizenId }),
                            signal: controller.signal,
                        });
                        if (!check.ok) {
                            setQueueMessage(check.status === 429 ? 'Terlalu banyak permintaan. Coba lagi dalam satu menit.' :
                                'Permintaan MDT gagal. Muat ulang halaman atau hubungi operator Roxwood.');
                            return;
                        }
                        const { ready } = await check.json();
                        if (controller.signal.aborted) return;
                        if (ready) {
                            setEligibilityRetry(previous => previous + 1);
                            return;
                        }
                        await new Promise(resolve => window.setTimeout(resolve, 3000));
                    }
                    if (!controller.signal.aborted) setQueueMessage('Profil belum diterima. Periksa Citizen ID atau minta operator memeriksa sesi MDT VPS.');
                })
                .catch((error: unknown) => {
                    if (error instanceof DOMException && error.name === 'AbortError') return;
                    setQueueMessage('');
                    setEligibilityCheckError(true);
                })
                .finally(() => {
                    if (!controller.signal.aborted) setEligibilityChecking(false);
                });
        }, suggestionSelected || citizenId.length === 8 ? 300 : 900);

        return () => {
            window.clearTimeout(timeout);
            controller.abort();
        };
    }, [form.data.consumer_name, suggestionsLoading, buyerSuggestions, suggestionSelected, unit, eligibilityRetry, can_operate_unit]);

    useEffect(() => {
        const scannedName = scanLabel && scanLabel !== 'Nama tidak terbaca' ? scanLabel.trim().toUpperCase() : '';
        const scannedId = form.data.consumer_name.trim();
        const search = scannedName ? scannedId.slice(0, 3) : scannedId;
        setBuyerSuggestions([]);
        if ((suggestionSelected && !scannedName) || search.length < 3) {
            setSuggestionsLoading(false);
            return;
        }

        const controller = new AbortController();
        setSuggestionsLoading(true);
        const timeout = window.setTimeout(() => {
            fetch(endpoint('/buyers', { query: search }), {
                headers: { Accept: 'application/json' },
                credentials: 'same-origin',
                signal: controller.signal,
            })
                .then(async (response) => {
                    if (!response.ok) throw new Error('Buyer search failed');
                    const buyers = (await response.json()) as PharmacyBuyerSuggestion[];
                    if (controller.signal.aborted) return;
                    if (!scannedName && buyers.some(buyer => buyer.citizen_id === scannedId) && !needsIdChoice(buyers, scannedId)) {
                        setSuggestionSelected(true);
                        setBuyerSuggestions([]);
                        return;
                    }
                    if (!scannedName) {
                        setBuyerSuggestions(buyers);
                        return;
                    }
                    const matches = buyers.filter(buyer => possibleScanCorrection(buyer, scannedId, scannedName));
                    setBuyerSuggestions(buyers.length < 10 && matches.length === 1 && !buyers.some(buyer => buyer.citizen_id === scannedId) ? matches : []);
                })
                .catch((error: unknown) => {
                    if (error instanceof DOMException && error.name === 'AbortError') return;
                    setBuyerSuggestions([]);
                })
                .finally(() => {
                    if (!controller.signal.aborted) setSuggestionsLoading(false);
                });
        }, 250);

        return () => {
            window.clearTimeout(timeout);
            controller.abort();
        };
    }, [form.data.consumer_name, suggestionSelected, unit, scanLabel]);

    useEffect(() => {
        const activityRefresh = window.setInterval(() => {
            if (!document.hidden) router.reload({ only: ['activities'] });
        }, 120_000);
        let polling = false;
        let disposed = false;
        let controller: AbortController | null = null;
        const refreshPresence = async () => {
            if (polling || disposed || document.hidden) return;
            polling = true;
            const revision = presenceRevision.current;
            controller = new AbortController();
            try {
                const response = await fetch(endpoint('/presence'), {
                    headers: { Accept: 'application/json' },
                    credentials: 'same-origin',
                    cache: 'no-store',
                    signal: controller.signal,
                });
                if (response.ok) {
                    const data = (await response.json()) as OnlineMedicsData;
                    if (!disposed && revision === presenceRevision.current) {
                        setLiveOnlineMedics(data);
                        setPresenceStatus(data.current_status);
                    }
                }
            } catch (error) {
                if (!(error instanceof DOMException && error.name === 'AbortError')) return;
            } finally {
                polling = false;
            }
        };
        document.addEventListener('visibilitychange', refreshPresence);
        const medicRefresh = window.setInterval(refreshPresence, 10_000);
        const transactionRefresh = window.setInterval(
            () => !document.hidden && router.reload({ only: ['transactions', 'summary', 'today_summary', 'top_consumers', 'medics', 'packages', 'server_now_ms'] }),
            30_000,
        );
        return () => {
            document.removeEventListener('visibilitychange', refreshPresence);
            window.clearInterval(activityRefresh);
            window.clearInterval(medicRefresh);
            window.clearInterval(transactionRefresh);
            disposed = true;
            controller?.abort();
        };
    }, [unit]);


    useEffect(() => {
        return () => {
            if (statusTimer.current !== null) window.clearTimeout(statusTimer.current);
        };
    }, []);

    useEffect(() => {
        const clientStart = Date.now();
        setLiveServerNow(server_now_ms);
        const clock = window.setInterval(() => setLiveServerNow(server_now_ms + Date.now() - clientStart), 1000);
        return () => window.clearInterval(clock);
    }, [server_now_ms]);

    useEffect(() => {
        if (firstActivityLoad.current) {
            firstActivityLoad.current = false;
            lastActivityId.current = activities[0]?.id ?? null;
            return;
        }
        if (activities.length === 0) return;
        if (!soundEnabled) {
            lastActivityId.current = activities[0].id;
            return;
        }
        if (lastActivityId.current === activities[0].id) return;
        lastActivityId.current = activities[0].id;
        const audio = audioContext.current;
        if (!audio) return;
        const oscillator = audio.createOscillator();
        const gain = audio.createGain();
        oscillator.type = 'sine';
        oscillator.frequency.setValueAtTime(740, audio.currentTime);
        oscillator.frequency.setValueAtTime(990, audio.currentTime + 0.09);
        gain.gain.setValueAtTime(0.0001, audio.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.12, audio.currentTime + 0.015);
        gain.gain.exponentialRampToValueAtTime(0.0001, audio.currentTime + 0.22);
        oscillator.connect(gain);
        gain.connect(audio.destination);
        oscillator.start();
        oscillator.stop(audio.currentTime + 0.23);
    }, [activities, soundEnabled]);

    async function toggleActivitySound() {
        if (soundEnabled) {
            setSoundEnabled(false);
            return;
        }
        audioContext.current = new AudioContext();
        await audioContext.current.resume();
        setSoundEnabled(true);
    }

    function selectBuyer(citizenId: string) {
        setScanLabel('');
        setIdentityOcrResult(null);
        setSuggestionSelected(true);
        setBuyerSuggestions([]);
        form.setData('consumer_name', citizenId);
        form.clearErrors('consumer_name');
    }

    const savingPersonal = useRef(false);
    const [personalError, setPersonalError] = useState('');
    useEffect(() => {
        if (!draftReady || !can_operate_unit || onlineLimitReached || form.processing) return;
        async function saveProfile(profile: {citizen_id:string;name:string;gender?:string;birth_date?:string}, key?:string) {
            const id = profile?.citizen_id;
            if (savingPersonal.current || !/^[A-Z0-9]{6,20}$/.test(id) || typeof profile?.name !== 'string' ||
                !profile.name.trim() || (normalizedBuyer && normalizedBuyer !== id)) {
                setPersonalError('Periksa Citizen ID. Draf konsumen lain tidak ditimpa.');
                return;
            }
            savingPersonal.current = true;
            setPersonalError('');
            try {
                const response = await fetch(endpoint('/mdt-personal'), {
                    method:'POST', credentials:'same-origin', redirect:'error',
                    headers:{Accept:'application/json','Content-Type':'application/json',...csrfHeaders()},
                    body:JSON.stringify({unit,citizen_id:id,name:profile.name,gender:profile.gender,birth_date:profile.birth_date}),
                });
                if (!response.ok || (await response.json()).saved !== true) throw Error();
                const input = document.querySelector<HTMLInputElement>('input[name="pharmacy-citizen-id"]');
                if (!input || (input.value && input.value.trim().toUpperCase() !== id)) {
                    setPersonalError('Profil tersimpan. Input sudah berubah dan tidak ditimpa.');
                    return;
                }
                selectBuyer(id);
                setPersonal({id,name:profile.name.trim(),saved:true});
                setRestored(false);
                setEligibilityRetry(previous => previous + 1);
                if (key) window.dispatchEvent(new CustomEvent('ems2-profile-saved',{detail:key}));
            } catch {
                setPersonalError('Profil belum tersimpan. Periksa sesi dan unit EMS2, lalu kirim ulang dari MDT.');
            } finally { savingPersonal.current = false; }
        }
        function extension(event: Event) {
            const {profile,key} = JSON.parse((event as CustomEvent<string>).detail);
            if (key) void saveProfile(profile,key);
        }
        function mobile(event: MessageEvent) {
            if (event.origin !== 'https://mdt.imeroleplay.com' || !window.opener || event.source !== window.opener ||
                event.data?.type !== 'ems2-mdt' || location.hash !== '#mdt-personal') return;
            history.replaceState(history.state,'',location.pathname + location.search);
            window.opener = null;
            void saveProfile(event.data.profile);
        }
        function stored(event: Event) {
            const {id,name} = JSON.parse((event as CustomEvent<string>).detail);
            if (!/^[A-Z0-9]{6,20}$/.test(id) || typeof name !== 'string' || (normalizedBuyer && normalizedBuyer !== id)) return;
            setPersonalError('');
            selectBuyer(id);
            setPersonal({id,name,saved:true});
            setRestored(false);
            setEligibilityRetry(previous => previous + 1);
        }
        window.addEventListener('ems2-mdt-stored',stored);
        window.addEventListener('ems2-profile',extension);
        window.addEventListener('message',mobile);
        if (location.hash === '#mdt-personal' && window.opener) window.opener.postMessage('ems2-ready','https://mdt.imeroleplay.com');
        return () => {
            window.removeEventListener('ems2-mdt-stored',stored);
            window.removeEventListener('ems2-profile',extension);
            window.removeEventListener('message',mobile);
        };
    }, [draftReady,can_operate_unit,onlineLimitReached,form.processing,normalizedBuyer,unit]);

    function receivePersonal(text: string) {
        const [,id,name,...rest] = text.split('|');
        if (!id || !/^[A-Z0-9]{6,20}$/.test(id) || !/[A-Z]/.test(id) || !name?.trim() || name.length > 150 || rest.length ||
            (normalizedBuyer && normalizedBuyer !== id)) {
            form.setError('consumer_name','Data MDT tidak valid atau Citizen ID berbeda. Kosongkan kolom untuk mengganti konsumen.');
            return;
        }
        selectBuyer(id);
        setPersonal({id,name:name.trim()});
        setRestored(false);
        setEligibilityRetry(previous => previous + 1);
    }

    useEffect(() => {
        if (!draftReady || !can_operate_unit || onlineLimitReached) return;
        const key = 'ems2-mdt-incoming';
        let raw;
        try {
            raw = sessionStorage.getItem(key);
            sessionStorage.removeItem(key);
        } catch { return; }
        if (!raw) return;
        try {
            const { text, expires } = JSON.parse(raw);
            if (expires > Date.now() && typeof text === 'string' && text.startsWith('EMS2-MDT|')) receivePersonal(text);
        } catch { return; }
    }, [draftReady, can_operate_unit, onlineLimitReached]);

    function submitTransaction(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (transactionCooldown > 0 || onlineCooldown > 0 || !canSubmitBuyer) return;
        const limit = confirmPackageLimits(packagesForForm(form.data, form_packages));
        if (!limit) return;
        form.transform((data) => ({ ...data, consumer_name: data.consumer_name.trim().toUpperCase(), confirm_over_limit: limit.confirmed,
            confirm_mdt_review: reviewAccepted,
            mdt_reported_name: personal?.id === normalizedBuyer ? personal.name : null,
            mdt_reported_id: personal?.id === normalizedBuyer ? personal.id : null,
        }));
        form.post(endpoint(), { onSuccess: () => { clearTransaction(); showStatus(reviewAccepted ? 'Transaksi tersimpan. Cek status Citizen ID saat penggajian.' : 'Transaksi farmasi berhasil disimpan.'); } });
    }

    function beginEdit(transaction: PharmacyTransaction) {
        const category = form_packages.find((item) => item.id === transaction.package_id)?.category;
        const custom = transaction.package_name.toLowerCase() === 'paket custom' || (category !== undefined && category !== 'bundle');
        const findCustomOption = (category: PackageOption['category'], qty: number) => {
            if (!qty) return null;
            const qtyForCategory = (item: PackageOption) =>
                category === 'bandage' ? item.bandage_qty : category === 'ifaks' ? item.ifaks_qty : item.painkiller_qty;
            return form_packages.find((item) => item.category === category && qtyForCategory(item) === qty)?.id ?? null;
        };
        editForm.setData({
            consumer_name: normalizeCitizenId(transaction.consumer_name),
            package_mode: custom ? 'custom' : 'bundle',
            package_main: custom ? null : transaction.package_id,
            package_bandage: custom ? category === 'bandage' ? transaction.package_id : findCustomOption('bandage', transaction.bandage_count) : null,
            package_ifaks: custom ? category === 'ifaks' ? transaction.package_id : findCustomOption('ifaks', transaction.ifaks_count) : null,
            package_painkiller: custom ? category === 'painkiller' ? transaction.package_id : findCustomOption('painkiller', transaction.painkiller_count) : null,
            keterangan: transaction.note ?? '',
            reason: '',
        });
        editForm.clearErrors();
        setEditingTransaction(transaction);
    }

    function submitEdit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!editingTransaction) return;
        const limit = confirmPackageLimits(packagesForForm(editForm.data, form_packages));
        if (!limit) return;
        editForm.transform((data) => ({
            ...data,
            confirm_over_limit: limit.confirmed,
            consumer_name: data.consumer_name.trim().toUpperCase(),
            reason: data.reason.trim(),
        }));
        editForm.post(endpoint(`/${editingTransaction.id}/update`), {
            onSuccess: () => {
                setEditingTransaction(null);
                editForm.reset();
                showStatus('Transaksi farmasi berhasil diperbarui.');
            },
        });
    }

    function submitDelete(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!deletingTransaction) return;
        deleteForm.transform((data) => ({ reason: data.reason.trim() }));
        deleteForm.post(endpoint(`/${deletingTransaction.id}/delete`), {
            onSuccess: () => {
                setDeletingTransaction(null);
                deleteForm.reset();
                showStatus('Transaksi farmasi berhasil dihapus.');
            },
        });
    }

    function submitBulkDelete(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (bulkDeleteForm.processing || !selectedTransactionIds.length || selectedCount>500) return;
        bulkDeleteForm.transform((data) => ({ ids: selectedTransactionIds, reason: data.reason.trim() }));
        bulkDeleteForm.post(endpoint('/bulk-delete'), {
            onSuccess: () => {
                setBulkDeleteOpen(false);
                setSelectedTransactionIds([]);
                bulkDeleteForm.reset();
                showStatus('Transaksi terpilih berhasil dihapus. Manager sudah diberi notifikasi.');
            },
        });
    }

    function togglePresence() {
        const nextStatus = presenceStatus === 'online' ? 'offline' : 'online';
        setTargetPresenceStatus(nextStatus);
        setPresenceDialogOpen(true);
    }

    function submitPresenceChange() {
        presenceRevision.current += 1;
        setPresenceBusy(true);
        router.post(endpoint('/status'), { status: targetPresenceStatus }, {
            preserveScroll: true,
            onSuccess: () => {
                setPresenceStatus(targetPresenceStatus);
                setPresenceDialogOpen(false);
                router.reload({ only: ['online_medics', 'activities'] });
                showStatus(targetPresenceStatus === 'online' ? 'Status Anda sekarang online.' : 'Status Anda sekarang offline.');
            },
            onError: (errors) => showStatus(Object.values(errors)[0]),
            onFinish: () => {
                presenceRevision.current += 1;
                setPresenceBusy(false);
            },
        });
    }

    function submitPresenceSettings(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        settingsForm.post(endpoint('/settings'), {
            preserveScroll: true,
            onSuccess: () => {
                setSettingsDialogOpen(false);
                showStatus('Pengaturan medis online berhasil diperbarui.');
                router.reload({ only: ['online_medics'] });
            },
        });
    }

    function submitForceOffline(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!forcingOfflineMedic) return;
        forceOfflineForm.transform((data) => ({ reason: data.reason.trim() }));
        forceOfflineForm.post(endpoint(`/${forcingOfflineMedic.user_id}/force-offline`), {
            preserveScroll: true,
            onSuccess: () => {
                setForcingOfflineMedic(null);
                forceOfflineForm.reset();
                showStatus('Medis berhasil di-force offline; sesi dan alasannya tercatat.');
                router.reload({ only: ['online_medics', 'activities'] });
            },
        });
    }

    return (
        <>
            <Head title="Rekap Farmasi" />
            <AppShell>
                <main className="bg-background min-h-full w-full space-y-5 p-3 sm:p-4 lg:p-6">
                    <div className="max-sm:contents sm:flex sm:flex-wrap sm:items-center sm:justify-between sm:gap-3">
                        <h1 className="sr-only sm:not-sr-only sm:flex sm:items-center sm:gap-2 sm:text-lg sm:font-semibold">
                            <Pill className="size-5 text-primary" aria-hidden="true" /> Rekap Farmasi
                        </h1>
                    {can_choose_unit && <nav aria-label="Unit" className="flex flex-wrap gap-2">
                        {['roxwood', 'alta'].map(selected => <Link key={selected} href={unitLink(selected)}
                            className={unit === selected ? 'bg-primary text-primary-foreground rounded-full px-4 py-2 text-sm' : 'border-border rounded-full border px-4 py-2 text-sm'}>
                            {selected === 'alta' ? 'Alta' : 'Roxwood'}
                        </Link>)}
                    </nav>}
                    </div>
                    <Card className="overflow-hidden py-0">
                        <div className="border-b px-4 py-4 sm:px-5">
                            <div className="flex items-center gap-2">
                                <ClipboardPlus className="text-primary size-5" />
                                <h2 className="font-semibold">Input Transaksi</h2>
                            </div>
                            <p className="text-muted-foreground mt-1 text-sm">
                                <time className="mt-1 block tabular-nums" dateTime={new Date(liveServerNow).toISOString()}>
                                    {jakartaClock.format(liveServerNow)}
                                </time>
                            </p>
                        </div>
                        <CardContent className="p-4 sm:p-5">
                            {!can_operate_unit && <p className="text-muted-foreground text-sm">Anda sedang melihat unit lain. Transaksi dan status jaga mengikuti unit akun Anda.</p>}
                            {visibleStatus && (
                                <p
                                    role="status"
                                    className="mb-4 rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800 transition-opacity"
                                >
                                    {visibleStatus}
                                </p>
                            )}
                            <form onSubmit={submitTransaction} autoComplete="off" className="space-y-5">
                                <fieldset disabled={!can_operate_unit || form.processing} className="space-y-5">
                                {restored && <p role="status" className="bg-muted rounded-lg p-3 text-sm">
                                    Draf transaksi dipulihkan. Periksa pembeli, paket, dan harga terbaru sebelum menyimpan.
                                </p>}
                                {onlineCooldown > 0 && (
                                    <div role="status" className="rounded-xl border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-950 dark:border-amber-900 dark:bg-amber-950/40 dark:text-amber-100">
                                        <p className="font-semibold">Cooldown Medis Online Masih Aktif</p>
                                        <p>Anda belum bisa melakukan transaksi atau kembali online. Sisa waktu {durationLabel(onlineCooldown)}.</p>
                                    </div>
                                )}
                                {onlineLimitReached && (
                                    <div role="alert" className="rounded-xl border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-950 dark:border-amber-900 dark:bg-amber-950/40 dark:text-amber-100">
                                        <p className="font-semibold">Jumlah medis yang sedang jaga farmasi sudah maksimal.</p>
                                        <p className="mt-1">Silakan hubungi medis yang sedang bertugas. Jika medis tersebut tidak tersedia, minta manager melakukan force offline melalui daftar Medis Online.</p>
                                    </div>
                                )}
                                <div className="grid gap-4 lg:grid-cols-2">
                                    <label className="grid content-start gap-2 text-sm font-medium">
                                        Citizen ID Konsumen
                                        <div className="relative">
                                            <div className="flex gap-2">
                                            <Input
                                                value={form.data.consumer_name}
                                                disabled={onlineLimitReached}
                                                autoComplete="new-password"
                                                name="pharmacy-citizen-id"
                                                data-mdt-unit={unit}
                                                data-mdt-ready={draftReady && can_operate_unit}
                                                onPaste={event => {
                                                    const text = event.clipboardData.getData('text').trim();
                                                    if (!text.startsWith('EMS2-MDT|')) return;
                                                    event.preventDefault();
                                                    receivePersonal(text);
                                                }}
                                                onChange={(event) => {
                                                    setIdentityOcrResult(null);
                                                    setScanLabel('');
                                                    setSuggestionSelected(false);
                                                    setPersonal(null);
                                                    const input = event.target.value;
                                                    // Keep spaces in patient name searches.
                                                    form.setData('consumer_name', /[0-9]/.test(input) ? normalizeCitizenId(input) : input.toUpperCase());
                                                    form.clearErrors('consumer_name');
                                                }}
                                                placeholder="Contoh RH39IQLC"
                                                pattern="[A-Z0-9]{6,20}"
                                                aria-autocomplete="list"
                                                aria-expanded={buyerSuggestions.length > 0}
                                                aria-controls="pharmacy-buyer-suggestions"
                                                aria-invalid={
                                                    !!form.errors.consumer_name || (!needsReview && !eligibilityChecking && eligibility?.eligible === false)
                                                }
                                            />
                                            <Button type="button" variant="outline" disabled={onlineLimitReached} onClick={() => { setIdentityScanOpen(true); }} aria-label="Scan KTP">
                                                <ScanLine className="size-4" /><span className="hidden sm:inline">Scan KTP</span>
                                            </Button>
                                            </div>
                                        {autocompleteOpen && (
                                                <div
                                                    id="pharmacy-buyer-suggestions"
                                                    role="listbox"
                                                    aria-label="Profil konsumen farmasi"
                                                    className="bg-popover absolute top-full left-0 z-20 mt-1 max-h-64 w-full overflow-y-auto rounded-xl border shadow-lg"
                                                >
                                                    {needsIdChoice(buyerSuggestions, form.data.consumer_name.trim()) && (
                                                        <div role="presentation" className="px-3 py-2 text-sm font-medium">
                                                            Ada beberapa ID dengan awalan yang sama. Cocokkan semua karakter dengan KTP sebelum memilih.
                                                        </div>
                                                    )}
                                                    {buyerSuggestions.map((buyer) => (
                                                        <Button variant="ghost"
                                                            key={buyer.citizen_id}
                                                            type="button"
                                                            role="option"
                                                            aria-selected="false"
                                                            className="h-auto min-w-0 justify-start whitespace-normal p-0 hover:bg-accent focus:bg-accent flex w-full flex-col items-start gap-0.5 border-b px-3 py-2.5 text-left last:border-b-0"
                                                            onMouseDown={(event) => event.preventDefault()}
                                                            onClick={() => selectBuyer(buyer.citizen_id)}
                                                        >
                                                            <span className="text-sm font-medium">
                                                                {buyer.patient_name || buyer.citizen_id}
                                                            </span>
                                                            <span className="text-muted-foreground text-xs">
                                                                Citizen ID: {buyer.citizen_id} · {buyer.last_transaction_at === "Belum pernah membeli" ? "" : "Pembelian terakhir "}
                                                                {buyer.last_transaction_at}
                                                            </span>
                                                        </Button>
                                                    ))}
                                                </div>
                                            )}
                                        </div>
                                        {offerCitizenId && !autocompleteOpen && (
                                            <Button
                                                type="button"
                                                variant="outline"
                                                disabled={onlineLimitReached}
                                                className="h-auto whitespace-normal break-all"
                                                onClick={() => selectBuyer(normalizedBuyer)}
                                            >
                                                Gunakan Citizen ID {normalizedBuyer}
                                            </Button>
                                        )}
                                        {scanLabel && suggestionSelected && buyerSuggestions.length === 1 && (
                                            <div role="status" className="space-y-1 text-sm">
                                                <p>Citizen ID hasil scan berbeda satu karakter dari riwayat {buyerSuggestions[0].patient_name}. Cocokkan nama dan ID dengan kartu sebelum memilih.</p>
                                                <Button type="button" variant="outline" disabled={onlineLimitReached} onClick={() => selectBuyer(buyerSuggestions[0].citizen_id)}>
                                                    Gunakan Citizen ID {buyerSuggestions[0].citizen_id}
                                                </Button>
                                            </div>
                                        )}
                                        {scanLabel && <span className="text-muted-foreground text-xs">Hasil scan: {scanLabel} · {form.data.consumer_name}. Periksa kembali sebelum menyimpan.</span>}
                                        {!autocompleteOpen && suggestionsLoading && form.data.consumer_name.trim().length >= 3 && (
                                            <span role="status" className="text-muted-foreground text-xs">
                                                Mencari profil konsumen…
                                            </span>
                                        )}
                                        {showEligibilityState && !queueMessage && eligibilityChecking && (
                                            <span role="status" className="text-muted-foreground text-xs">
                                                Memeriksa data konsumen…
                                            </span>
                                        )}
                                        {showEligibilityState && eligibility?.mdt_status === 'found' && (
                                            <div className="grid grid-cols-2 gap-x-2 gap-y-1.5 rounded-lg border border-emerald-200 bg-emerald-50/70 px-2.5 py-1.5 text-xs leading-4 [overflow-wrap:anywhere] dark:border-emerald-900 dark:bg-emerald-950/30 lg:grid-cols-[1.15fr_0.8fr_1.4fr_1fr]">
                                                <div>
                                                    <p className="text-muted-foreground text-[11px]">Nama</p>
                                                    <p className="font-semibold text-foreground">{eligibility.profile_name || '—'}</p>
                                                </div>
                                                <div>
                                                    <p className="text-muted-foreground text-[11px]">Jenis Kelamin</p>
                                                    <p className="font-semibold text-foreground">{formatIndonesianGender(eligibility.profile_gender)}</p>
                                                </div>
                                                <div>
                                                    <p className="text-muted-foreground text-[11px]">Lahir</p>
                                                    <p className="font-semibold text-foreground">
                                                        {eligibility.profile_birth_date
                                                            ? formatIndonesianBirthDate(eligibility.profile_birth_date)
                                                            : '—'}
                                                        {profileAge !== null && <span className="whitespace-nowrap font-normal"> ({profileAge} th)</span>}
                                                    </p>
                                                </div>
                                                <div className="min-w-0 break-words">
                                                    <p className="text-muted-foreground text-[11px]">Pekerjaan</p>
                                                    <p className="font-semibold">{consumerJob(eligibility.profile_job)}</p>
                                                </div>
                                                {eligibility.history && (
                                                    <dl className="col-span-full grid grid-cols-[1.55fr_0.8fr_1fr] gap-x-2 border-t border-emerald-600/20 pt-1.5 sm:grid-cols-[2fr_1.4fr_1fr]">
                                                        <div>
                                                            <dt className="text-muted-foreground text-[11px]">Pembelian Terakhir</dt>
                                                            <dd className="font-semibold">{eligibility.history.last_purchase ? eligibility.history.last_purchase + '\u00a0WIB' : 'Belum pernah membeli'}</dd>
                                                        </div>
                                                        <div>
                                                            <dt className="text-muted-foreground text-[11px]">Transaksi</dt>
                                                            <dd className="font-semibold tabular-nums">{countFormat.format(eligibility.history.transaction_count)}</dd>
                                                        </div>
                                                        <div>
                                                            <dt className="text-muted-foreground text-[11px]">Total Belanja</dt>
                                                            <dd className="font-semibold tabular-nums">{moneyFormat.format(eligibility.history.total_spent)}</dd>
                                                        </div>
                                                    </dl>
                                                )}
                                                {birthdayMessage && (
                                                    <p role="status" className="font-medium text-emerald-800 dark:text-emerald-300 col-span-full">
                                                        {birthdayMessage}
                                                    </p>
                                                )}
                                                {unit === 'roxwood' && import.meta.env.VITE_DAILY_ADVICE === '1' && (
                                                    <DailyAdvice
                                                        key={form.data.consumer_name + ':' + Math.floor((liveServerNow + 7 * 3600000) / 86400000)}
                                                        citizenId={form.data.consumer_name.trim().toUpperCase()}
                                                    />
                                                )}
                                            </div>
                                        )}
                                        {showEligibilityState && eligibility?.mdt_status === 'found' && cooperation && (
                                            <div role="status" className="rounded-xl border border-primary/25 bg-primary/5 p-3 text-sm">
                                                <p className="font-semibold">Anggota kerja sama · {cooperation.institution_name}</p>
                                                <p className="mt-1 text-muted-foreground">
                                                    Periode {cooperation.period_key} ·{' '}
                                                    {cooperation.claim_scope === 'per_institution' ? 'Per instansi' : 'Per orang'}
                                                </p>
                                                <p className="mt-1 text-muted-foreground">
                                                    Paket yang memenuhi syarat dan belum diklaim pada periode ini diberikan gratis.
                                                </p>
                                            </div>
                                        )}
                                        {personalError && <p role="alert" className="text-sm text-destructive">{personalError}</p>}
                                        {personal?.id === normalizedBuyer && <p role="status" data-mdt-received={personal.id} data-mdt-name={personal.name} className="rounded-lg border bg-muted p-3 text-sm font-medium">Profil MDT pribadi {personal.saved ? 'tersimpan' : 'diterima'} · {personal.name} · {personal.id}</p>}
                                        {showEligibilityState && needsReview && (
                                            <div className="space-y-2 rounded-xl border border-amber-400 bg-amber-50 p-3 text-sm text-amber-950 dark:bg-amber-950 dark:text-amber-100">
                                                <strong>Citizen ID belum terverifikasi</strong>
                                                <p>Tunggu hasil MDT atau simpan sekarang. Jika belum terverifikasi saat disimpan, transaksi akan ditandai untuk pemeriksaan saat penggajian.</p>
                                                <label className="flex items-start gap-2 font-medium">
                                                    <input type="checkbox" className="mt-1" checked={reviewAccepted} onChange={e => setReviewId(e.target.checked ? normalizedBuyer : '')} />
                                                    Saya sudah memeriksa ID {normalizedBuyer} dan setuju untuk cek ulang saat penggajian.
                                                </label>
                                            </div>
                                        )}
                                        {showEligibilityState && queueMessage && (
                                            <p role="status" className="text-sm font-medium">{queueMessage}</p>
                                        )}
                                        {showEligibilityState && eligibility?.mdt_status === 'not_found' && (
                                            <span role="alert" className="block break-words rounded-lg border border-destructive/40 bg-red-50 p-3 text-sm text-red-800 dark:bg-red-950/50 dark:text-red-200">
                                                <strong className="block font-mono">{normalizedBuyer}</strong>
                                                {eligibility.message}
                                            </span>
                                        )}
                                        {showEligibilityState && !queueMessage && !needsReview && eligibility && !eligibility.eligible && eligibility.mdt_status !== 'not_found' && !retryAvailable && (
                                            <span role="alert" className="text-destructive text-xs">
                                                {canOpenMdt && ['auth_required', 'unavailable'].includes(eligibility.mdt_status)
                                                    ? 'Profil belum tersedia secara lokal. Sinkronkan profil dari MDT lewat ekstensi Firefox, lalu kembali ke halaman ini.'
                                                    : eligibility.message}{' '}
                                                {eligibility.transaction_time && (
                                                    <>
                                                        Paket {eligibility.package_name} sudah dibeli hari{' '}
                                                        {formatWeekday(eligibility.transaction_weekday)},{' '}
                                                        {eligibility.transaction_time} WIB dan dilayani oleh{' '}
                                                        {eligibility.medic_name}. Bisa membeli lagi dalam{' '}
                                                        {formatWait(
                                                            Math.max(
                                                                0,
                                                                Math.ceil(
                                                                    ((eligibility.available_at_ms ?? liveServerNow) -
                                                                        liveServerNow) /
                                                                        1000,
                                                                ),
                                                            ),
                                                        )}
                                                        .
                                                    </>
                                                )}
                                            </span>
                                        )}
                                        {showEligibilityState && !eligibilityChecking &&
                                            (eligibilityCheckError || eligibility?.mdt_status === 'auth_required' || eligibility?.mdt_status === 'unavailable') && (
                                            <div className="flex flex-wrap items-center gap-3 text-sm">
                                                <button type="button" className="text-primary font-medium underline underline-offset-4"
                                                    onClick={() => { setEligibilityRetry(previous => previous + 1); }}>
                                                    Periksa ulang Citizen ID
                                                </button>
                                                {canOpenMdt && <a href={`https://mdt.imeroleplay.com/profile/${normalizedBuyer}`} target="_blank" rel="noopener noreferrer" className="underline underline-offset-4">
                                                    Buka MDT
                                                </a>}
                                            </div>
                                        )}
                                        {showEligibilityState && eligibility && canPurchase && !eligibility.eligible && (
                                            <span
                                                role="status"
                                                className="text-emerald-700 text-xs dark:text-emerald-400"
                                            >
                                                Masa tunggu selesai. Citizen ID dapat membeli lagi hari ini.
                                            </span>
                                        )}
                                        {showEligibilityState && eligibility?.eligible && (
                                            <span
                                                role="status"
                                                className="text-emerald-700 text-xs dark:text-emerald-400"
                                            >
                                                Citizen ID tersedia untuk transaksi hari ini.
                                            </span>
                                        )}
                                        {showEligibilityState && eligibilityCheckError && (
                                            <span role="status" className="text-muted-foreground text-xs">
                                                Pemeriksaan otomatis tidak tersedia; server tetap memeriksa sebelum
                                                transaksi disimpan.
                                            </span>
                                        )}
                                        {form.errors.consumer_name && (
                                            <span className="text-destructive text-xs">
                                                {form.errors.consumer_name}
                                            </span>
                                        )}
                                        {form.errors.package_mode && (
                                            <span role="alert" className="text-destructive text-xs">
                                                {form.errors.package_mode}
                                            </span>
                                        )}
                                    </label>
                                    <label className="grid content-start gap-2 text-sm font-medium">
                                        Pilihan Paket
                                        <PackagePicker
                                            label={'Pilihan Paket'}
                                            packages={form_packages}
                                            category="bundle"
                                            value={String(form.data.package_mode === 'custom' ? 'custom' : (form.data.package_main ?? ''))}
                                            onValueChange={(value) => {
                                                if (value === 'custom')
                                                    form.setData((data) => ({
                                                        ...data,
                                                        package_mode: 'custom',
                                                        package_main: null,
                                                    }));
                                                else
                                                    form.setData((data) => ({
                                                        ...data,
                                                        package_mode: 'bundle',
                                                        package_main: value
                                                            ? Number(value)
                                                            : null,
                                                    }));
                                            }}
                                            invalid={!!form.errors.package_mode || !!form.errors.package_main}
                                        />
                                        {(form.errors.package_mode || form.errors.package_main) && (
                                            <span className="text-destructive text-xs">
                                                {form.errors.package_mode || form.errors.package_main}
                                            </span>
                                        )}
                                    </label>
                                </div>
                                {form.data.package_mode === 'custom' && (
                                    <div className="grid gap-4 sm:grid-cols-3">
                                        {(
                                            [
                                                ['package_bandage', 'Paket Bandage', 'bandage'],
                                                ['package_ifaks', 'Paket IFAKS', 'ifaks'],
                                                ['package_painkiller', 'Paket Painkiller', 'painkiller'],
                                            ] as const
                                        ).map(([field, label, category]) => (
                                            <label key={field} className="grid gap-2 text-sm font-medium">
                                                {label}
                                                <PackagePicker
                                                    label={label}
                                                    packages={form_packages}
                                                    category={category}
                                                    value={String(form.data[field] ?? '')}
                                                    onValueChange={(value) =>
                                                        form.setData(
                                                            field,
                                                            value ? Number(value) : null,
                                                        )
                                                    }
                                                />
                                            </label>
                                        ))}
                                    </div>
                                )}
                                <label className="grid gap-2 text-sm font-medium">
                                    Keterangan <span className="text-muted-foreground font-normal">Opsional</span>
                                    <Input
                                        value={form.data.keterangan}
                                        onChange={(event) => form.setData('keterangan', event.target.value)}
                                        placeholder="Catatan transaksi"
                                        maxLength={500}
                                    />
                                </label>
                                {form.errors.package_mode && form.data.package_mode === 'custom' && (
                                    <p className="text-destructive text-sm">{form.errors.package_mode}</p>
                                )}
                                <div className="grid gap-3 rounded-2xl border bg-muted/20 p-4 sm:grid-cols-4">
                                    <div>
                                        <p className="text-muted-foreground text-xs">Jumlah item</p>
                                        <p className="mt-1 font-semibold">{countFormat.format(transactionItems)}</p>
                                    </div>
                                    <div>
                                        <p className="text-muted-foreground text-xs">Bandage / IFAKS / Painkiller</p>
                                        <p className="mt-1 font-semibold">
                                            {selectedPackages.reduce((sum, item) => sum + item.bandage_qty, 0)} /{' '}
                                            {selectedPackages.reduce((sum, item) => sum + item.ifaks_qty, 0)} /{' '}
                                            {selectedPackages.reduce((sum, item) => sum + item.painkiller_qty, 0)}
                                        </p>
                                    </div>
                                    <div>
                                        <p className="text-muted-foreground text-xs">Bonus medis 40%</p>
                                        <p className="mt-1 font-semibold">
                                            {moneyFormat.format(Math.floor(transactionTotal * 0.4))}
                                        </p>
                                    </div>
                                    <div>
                                        <p className="text-muted-foreground text-xs">Total transaksi</p>
                                        <p className="mt-1 font-semibold">{moneyFormat.format(transactionTotal)}</p>
                                        {transactionDiscount > 0 && (
                                            <p className="mt-1 text-xs text-emerald-700 dark:text-emerald-400">
                                                Diskon kerja sama {moneyFormat.format(transactionDiscount)}
                                            </p>
                                        )}
                                    </div>
                                </div>
                                <div className="flex flex-wrap justify-end gap-2">
                                    <Button type="button" variant="outline" onClick={clearTransaction} disabled={form.processing}>
                                        Bersihkan
                                    </Button>
                                    <Button
                                        type="submit"
                                        disabled={
                                            form.processing ||
                                            transactionCooldown > 0 ||
                                            onlineCooldown > 0 ||
                                            onlineLimitReached ||
                                            transactionTotal <= 0 ||
                                            !canSubmitBuyer
                                        }
                                    >
                                        <ClipboardPlus />
                                        {form.processing ? 'Menyimpan…' : reviewAccepted ? 'Simpan untuk cek ulang' : 'Simpan Transaksi'}
                                    </Button>
                                </div>
                                {transactionCooldown > 0 && (
                                    <p role="status" className="text-muted-foreground text-sm">
                                        Anda baru saja menyimpan transaksi. Tunggu {transactionCooldown} detik sebelum transaksi berikutnya.
                                    </p>
                                )}
                                </fieldset>
                            </form>
                            <details className="mt-4 rounded-xl border px-4 py-3 text-sm">
                                <summary className="cursor-pointer font-medium">MDT pribadi · Unduh alat bantu</summary>
                                <p className="my-3">Login sendiri di MDT dan buka profil konsumen. Kirim dari ekstensi laptop atau bookmark versi 1.4. Nama, tanggal lahir dan jenis kelamin yang tersedia langsung disimpan di unit aktif. Tab MDT tetap terbuka.</p>
                                <div className="flex flex-wrap gap-4 text-primary underline">
                                    <a href="/mdt-personal/EMS2-MDT-1.4.zip" download>Unduh ekstensi laptop</a>
                                    <a href="/mdt-personal/index.html?v=1.4" target="_blank" rel="noopener noreferrer">Panduan laptop, Android dan iPhone</a>
                                    <a href="https://mdt.imeroleplay.com/" target="_blank" rel="noopener noreferrer">Login MDT pribadi</a>
                                </div>
                            </details>
                        </CardContent>
                    </Card>

                    <Frame>
                        <FrameHeader className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
                            <h2 className="text-sm font-semibold">Rekap Hari Ini</h2>
                            <a href="#medis-online" className="text-sm font-medium underline-offset-4 hover:underline">
                                {liveOnlineMedics.medics.length} medis online
                            </a>
                        </FrameHeader>
                        <FramePanel className="grid grid-cols-2 gap-x-4 gap-y-5 lg:grid-cols-4">
                            <SummaryCard label="Total Transaksi" value={countFormat.format(today_summary.transaction_count)} icon={<ShoppingCart />} />
                            <SummaryCard label="Total Penjualan" value={moneyFormat.format(today_summary.total_revenue)} icon={<Wallet />} />
                            <SummaryCard label="Bonus Medis 40%" value={moneyFormat.format(today_summary.estimated_bonus)} icon={<Activity />} />
                            <SummaryCard label="Jumlah Item" value={countFormat.format(today_summary.item_count)} icon={<Package />} />
                        </FramePanel>
                    </Frame>

                    <section className="grid gap-4 xl:grid-cols-2">
                        <Card className="gap-0 overflow-hidden py-0">
                            <div className="flex items-center justify-between gap-3 border-b px-4 py-4 sm:px-5">
                                <div>
                                    <h2 className="font-semibold">Aktivitas</h2>
                                    <p className="text-muted-foreground mt-1 text-sm">Aktivitas terbaru di unit.</p>
                                </div>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={toggleActivitySound}
                                    aria-pressed={soundEnabled}
                                >
                                    {soundEnabled ? <Volume2 /> : <VolumeX />}
                                    {soundEnabled ? 'SFX aktif' : 'Aktifkan SFX'}
                                </Button>
                            </div>
                            <CardContent className="max-h-[28rem] space-y-0 overflow-y-auto p-0">
                                {activities.length ? (
                                    activities.map((activity, index) => (
                                        <div
                                            key={activity.id}
                                            className={`flex gap-3 px-4 py-3 sm:px-5 ${index ? 'border-t' : ''}`}
                                        >
                                            <MedicPortrait name={activity.medic_name} src={activity.photo_url} />
                                            <div className="min-w-0">
                                                <p className="text-sm font-medium">{activity.medic_name} <span className="text-muted-foreground ml-1 text-xs">{activityIcon(activity.activity_type)}</span></p>
                                                <p className="mt-0.5 text-sm">{activityDescription(activity)}</p>
                                                <p className="text-muted-foreground mt-1 text-xs">
                                                    {activity.created_at}
                                                </p>
                                            </div>
                                        </div>
                                    ))
                                ) : (
                                    <p className="text-muted-foreground px-5 py-10 text-center text-sm">
                                        Belum ada aktivitas terbaru.
                                    </p>
                                )}
                            </CardContent>
                        </Card>

                        <Card className="gap-0 overflow-hidden py-0">
                            <div className="flex flex-wrap items-center justify-between gap-3 border-b px-4 py-4 sm:px-5">
                                <div>
                                    <h2 id="medis-online" className="scroll-mt-24 font-semibold">Medis Online</h2>
                                    <p className="text-muted-foreground mt-1 text-sm">
                                        Data diperbarui otomatis setiap 2 detik. Prioritas transaksi paling sedikit ditampilkan di atas.
                                    </p>
                                </div>
                                <div className="flex gap-2">
                                    <Button
                                        type="button"
                                        variant={presenceStatus === 'online' ? 'default' : 'outline'}
                                        disabled={!can_operate_unit || presenceBusy || (presenceStatus !== 'online' && (onlineLimitReached || onlineCooldown > 0))}
                                        onClick={togglePresence}
                                    >
                                        <span className={`mr-2 size-2 rounded-full ${presenceStatus === 'online' ? 'bg-emerald-300' : 'bg-muted-foreground/50'}`} />
                                        {presenceBusy ? 'Memperbarui…' : presenceStatus === 'online' ? 'Online · Akhiri sesi' : 'Offline · Mulai sesi'}
                                    </Button>
                                    <span className="rounded-full bg-emerald-100 px-2.5 py-1 text-xs font-medium text-emerald-800">
                                        {liveOnlineMedics.medics.length} orang
                                    </span>
                                    <span className="rounded-full bg-muted px-2.5 py-1 text-xs">
                                        {liveOnlineMedics.max_online_medics > 0
                                            ? `Maksimal ${liveOnlineMedics.max_online_medics} medis`
                                            : 'Tanpa batas'}
                                    </span>
                                    {liveOnlineMedics.can_manage_settings && (
                                        <Button type="button" size="icon" variant="outline" aria-label="Pengaturan medis online" onClick={() => setSettingsDialogOpen(true)}>
                                            <Settings2 className="size-4" />
                                        </Button>
                                    )}
                                </div>
                            </div>
                            <CardContent className="max-h-[28rem] space-y-3 overflow-y-auto p-4 sm:p-5">
                                {liveOnlineMedics.medics.length ? (
                                    liveOnlineMedics.medics.map((medic) => (
                                        <div key={medic.user_id} className="rounded-2xl border p-4">
                                            <div className="flex flex-wrap items-start justify-between gap-2">
                                                <div className="flex min-w-0 items-center gap-3">
                                                    <MedicPortrait name={medic.full_name} src={medic.has_photo ? `/dashboard/medical-directory/${medic.user_id}/photo?unit=${unit}` : null} />
                                                    <div className="min-w-0 [overflow-wrap:anywhere]">
                                                    <p className="font-semibold">{medic.full_name}</p>
                                                    <p className="text-muted-foreground mt-1 text-xs">
                                                        {medic.position} · {medic.role} · {medic.division}
                                                    </p>
                                                    </div>
                                                </div>
                                                <div className="flex gap-2">
                                                    <span className="rounded-full bg-muted px-2.5 py-1 text-xs">
                                                        Minggu ini: {countFormat.format(medic.weekly_transactions)} trx
                                                    </span>
                                                    <span className="rounded-full bg-muted px-2.5 py-1 text-xs">
                                                        Batch {medic.batch ?? '—'}
                                                    </span>
                                                    {liveOnlineMedics.can_manage_settings && (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="destructive"
                                                            onClick={() => {
                                                                forceOfflineForm.reset();
                                                                setForcingOfflineMedic(medic);
                                                            }}
                                                        >
                                                            Force Offline
                                                        </Button>
                                                    )}
                                                </div>
                                            </div>
                                            <div className="text-muted-foreground mt-3 flex flex-wrap gap-x-5 gap-y-1 text-xs">
                                                <span>
                                                    <strong className="text-foreground">Join:</strong>{' '}
                                                    {durationLabel(medic.joined_days * 86400)}
                                                </span>
                                                <span>
                                                    <strong className="text-foreground">Online:</strong>{' '}
                                                    {durationLabel(medic.current_online_seconds)}
                                                </span>
                                            </div>
                                            <div className="mt-3 grid grid-cols-2 gap-2 xl:grid-cols-4">
                                                <OnlineStat
                                                    label="Transaksi Hari Ini"
                                                    value={`${countFormat.format(medic.today_transactions)} trx`}
                                                />
                                                <OnlineStat
                                                    label="Total Seluruh Transaksi"
                                                    value={`${countFormat.format(medic.all_transactions)} trx`}
                                                />
                                                <OnlineStat
                                                    label="Pendapatan Hari Ini"
                                                    value={moneyFormat.format(medic.today_revenue)}
                                                />
                                                <OnlineStat
                                                    label="Bonus Hari Ini"
                                                    value={moneyFormat.format(medic.today_bonus)}
                                                />
                                            </div>
                                        </div>
                                    ))
                                ) : (
                                    <p className="text-muted-foreground px-2 py-10 text-center text-sm">
                                        Tidak ada medis yang sedang online.
                                    </p>
                                )}
                            </CardContent>
                        </Card>
                    </section>


                    <Card className="py-0">
                        <CardContent className="space-y-3 p-4 sm:p-5">
                            <h2 className="font-semibold">Filter Tanggal</h2>
                            <form
                                method="get"
                                action="/dashboard/pharmacy-summary"
                                className="grid gap-3 sm:grid-cols-2 xl:grid-cols-[minmax(16rem,1fr)_minmax(12rem,auto)_auto_auto_auto_auto] xl:items-end"
                            >
                                <input type="hidden" name="unit" value={unit} />
                                {show_all && <input type="hidden" name="show_all" value="1" />}
                                <label className="grid gap-1.5 text-sm font-medium">
                                    Cari transaksi
                                    <span className="relative">
                                        <Search className="text-muted-foreground absolute top-2.5 left-3 size-4" />
                                        <Input
                                            name="search"
                                            defaultValue={search}
                                            placeholder="Nama pasien, medis, atau paket..."
                                            className="pl-9"
                                        />
                                    </span>
                                </label>
                                <label className="grid gap-1.5 text-sm font-medium">
                                    Rentang Tanggal
                                    <Select name="range" value={selectedRange} onValueChange={(value) => value && setSelectedRange(value)}>
                                        <SelectTrigger className="w-full">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="today">Hari ini</SelectItem>
                                            <SelectItem value="yesterday">Kemarin</SelectItem>
                                            <SelectItem value="last7">7 hari terakhir</SelectItem>
                                            <SelectItem value="week1">3 minggu lalu</SelectItem>
                                            <SelectItem value="week2">2 minggu lalu</SelectItem>
                                            <SelectItem value="week3">Minggu lalu</SelectItem>
                                            <SelectItem value="week4">Minggu ini</SelectItem>
                                            <SelectItem value="month1">Bulan ini</SelectItem>
                                            <SelectItem value="custom">Custom (pilih tanggal)</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </label>
                                <label className="grid gap-1.5 text-sm font-medium">
                                    Dari tanggal
                                    <Input type="date" name="from" defaultValue={from} onChange={() => setSelectedRange('custom')} />
                                </label>
                                <label className="grid gap-1.5 text-sm font-medium">
                                    Sampai tanggal
                                    <Input type="date" name="to" defaultValue={to} onChange={() => setSelectedRange('custom')} />
                                </label>
                                <Button type="submit" variant="outline">
                                    <Search /> Cari
                                </Button>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    render={<Link href={endpoint()} />}
                                >
                                    Reset
                                </Button>
                            </form>
                            <p className="text-muted-foreground text-sm">Rentang aktif: {from} – {to}</p>
                            <p className="text-muted-foreground text-sm">
                                Jam duty bulan {new Intl.DateTimeFormat('id-ID', { month: 'long', year: 'numeric', timeZone: 'Asia/Jakarta' }).format(new Date(liveServerNow))}:{' '}
                                <strong className="text-foreground">{monthlyDutyLabel}</strong>
                                {monthlyDutyLabel === 'Tidak tersedia' && <button className="ml-2 underline" type="button" onClick={() => setDutyRetry(n => n+1)}>Coba lagi</button>}
                            </p>
                        </CardContent>
                    </Card>

                    <section aria-label="Rekap periode terpilih" className="bg-card grid gap-5 rounded-xl border p-5 sm:grid-cols-2 xl:grid-cols-4">
                        <SummaryCard
                            label="Total Transaksi"
                            value={countFormat.format(summary.transaction_count)}
                            detail="transaksi saya pada rentang aktif"
                            icon={<ShoppingCart />}
                        />
                        <SummaryCard
                            label="Total Penjualan"
                            value={moneyFormat.format(summary.total_revenue)}
                            detail="penjualan saya pada rentang aktif"
                            icon={<Wallet />}
                        />
                        <SummaryCard
                            label="Estimasi Bonus Medis 40%"
                            value={moneyFormat.format(summary.estimated_bonus)}
                            detail="40% dari nilai transaksi"
                            icon={<Activity />}
                        />
                        <SummaryCard
                            label="Jumlah Item"
                            value={countFormat.format(summary.item_count)}
                            detail="bandage, IFAKS, painkiller"
                            icon={<Package />}
                        />
                    </section>

                    <section className="grid gap-5 xl:grid-cols-2">
                        <DataTable title="Rekap Bonus" subtitle="Bonus medis 40% pada rentang tanggal aktif, diurutkan berdasarkan jumlah transaksi">
                            <Table className="w-full min-w-[680px] border-collapse text-left text-sm">
                                <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300">
                                    <TableRow>
                                        {['#', 'Nama Medis', 'Jabatan', 'Transaksi', 'Penjualan', 'Bonus 40%'].map(
                                            (label) => (
                                                <TableHead
                                                    key={label}
                                                    className="whitespace-nowrap border-b border-r px-3 py-3 last:border-r-0"
                                                >
                                                    {label}
                                                </TableHead>
                                            ),
                                        )}
                                    </TableRow>
                                </TableHeader>
                                <TableBody className="divide-y">
                                    {medics.map((medic, index) => (
                                        <TableRow key={`${medic.medic_name}-${medic.position}`} className="hover:bg-muted/40">
                                            <TableCell className="px-3 py-3">{index + 1}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 font-medium">
                                                <div className="flex items-center gap-3"><MedicPortrait name={medic.medic_name} src={medic.photo_url} />{medic.medic_name}</div>
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{medic.position}</TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(medic.transaction_count)}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 text-right">
                                                {moneyFormat.format(medic.total_revenue)}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 text-right">
                                                {moneyFormat.format(medic.estimated_bonus)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                    {medics.length === 0 && (
                                        <EmptyRow columns={6} text="Belum ada transaksi farmasi pada periode ini." />
                                    )}
                                </TableBody>
                            </Table>
                        </DataTable>

                        <DataTable title="Paket Farmasi Terlaris" subtitle="Ringkasan paket dan jumlah item">
                            <Table className="w-full min-w-[600px] border-collapse text-left text-sm">
                                <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300">
                                    <TableRow>
                                        {['Nama Paket', 'Transaksi', 'Penjualan', 'Bandage', 'IFAKS', 'Painkiller'].map(
                                            (label) => (
                                                <TableHead
                                                    key={label}
                                                    className="whitespace-nowrap border-b border-r px-3 py-3 last:border-r-0"
                                                >
                                                    {label}
                                                </TableHead>
                                            ),
                                        )}
                                    </TableRow>
                                </TableHeader>
                                <TableBody className="divide-y">
                                    {packages.map((item) => (
                                        <TableRow key={item.package_name} className="hover:bg-muted/40">
                                            <TableCell className="whitespace-nowrap px-3 py-3 font-medium">
                                                {item.package_name}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(item.transaction_count)}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 text-right">
                                                {moneyFormat.format(item.total_revenue)}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(item.bandage_count)}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(item.ifaks_count)}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(item.painkiller_count)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                    {packages.length === 0 && (
                                        <EmptyRow columns={6} text="Belum ada paket terjual pada periode ini." />
                                    )}
                                </TableBody>
                            </Table>
                        </DataTable>
                    </section>

                    <Card>
                        <CardContent className="space-y-3">
                            <div><h2 className="font-semibold">Konsumen Teratas</h2>
                                <p className="text-muted-foreground text-sm">Pembelian terbanyak per periode.</p></div>
                            <div className="divide-y">
                                {['Mingguan', 'Bulanan', '3 Bulan'].map(period => {
                                    const consumer = top_consumers.find(item => item.period === period);
                                    return <div key={period} className="grid gap-1 py-3 sm:grid-cols-[8rem_1fr]">
                                        <p className="text-muted-foreground text-sm">{period}</p>
                                        <div><p className="font-medium">{consumer?.consumer_name ?? '—'}</p>
                                            <p className="text-muted-foreground text-sm">{countFormat.format(consumer?.transaction_count ?? 0)} transaksi · {moneyFormat.format(consumer?.total_spent ?? 0)}</p>
                                            <p className="text-muted-foreground text-sm">BD {consumer?.bandage_count ?? 0} · IF {consumer?.ifaks_count ?? 0} · PK {consumer?.painkiller_count ?? 0}</p>
                                            <p className="text-muted-foreground text-sm">Terakhir: {consumer?.last_transaction_at ?? '—'}</p>
                                        </div>
                                    </div>;
                                })}
                            </div>
                        </CardContent>
                    </Card>

                    <DataTable
                        title="Riwayat Transaksi Farmasi"
                        subtitle={`${transactions.length} transaksi ditampilkan (maksimal 500 transaksi terbaru). Waktu WIB diperbarui otomatis; status transaksi diperiksa setiap 30 detik.`}
                    >
                        <div className="flex flex-wrap items-center justify-between gap-2 border-b p-3">
                            <div className="flex flex-wrap items-center gap-2">
                                <span className="text-muted-foreground text-sm">{show_all ? 'Semua medis' : 'Transaksi saya'}</span>
                                <Button type="button" variant="outline" size="sm" render={<Link href={endpoint('', { search, range, from, to, ...(show_all ? {} : { show_all: '1' }) })} />}>
                                    {show_all ? 'Hanya transaksi saya' : 'Tampilkan semua medis'}
                                </Button>
                                <Button type="button" variant="outline" size="sm" render={<a href={endpoint('/export', { search, range, from, to, ...(show_all ? { show_all: '1' } : {}) })} download />}>
                                    <Download /> Ekspor Excel
                                </Button>
                            </div>
                            <label className="flex items-center gap-2 text-sm">
                                <Checkbox
                                    
                                    aria-label="Pilih semua transaksi yang dapat diedit"
                                    disabled={!editable.length}
                                    checked={editable.length>0 && selectedTransactionIds.length===editable.length}
                                    indeterminate={selectedTransactionIds.length>0 && selectedTransactionIds.length<editable.length}
                                    onCheckedChange={checked=>setSelectedTransactionIds(checked ? editable.map(t=>t.id) : [])}
                                />
                                Pilih semua hasil yang dapat dikelola ({editable.length})
                            </label>
                            {!!checkedIds.length && <Button type="button" variant="outline" size="sm" onClick={()=>setSelectedTransactionIds([])}>Batalkan semua pilihan</Button>}
                            <Button type="button" variant="destructive" size="sm" disabled={!selectedTransactionIds.length} onClick={() => { bulkDeleteForm.reset(); bulkDeleteForm.clearErrors(); setBulkDeleteOpen(true); }}>
                                Hapus terpilih ({selectedTransactionIds.length})
                            </Button>
                        </div>
                        <div className="px-3 pt-3">{salesTable.controls}</div>
                        <Table className="w-full min-w-[1350px] border-collapse text-left text-sm">
                            <TableHeader className="bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground dark:bg-muted dark:text-slate-300">
                                <TableRow>
                                    <TableHead className="border-b border-r px-3 py-3">Pilih</TableHead>
                                    {[
                                        'Waktu Transaksi (WIB)',
                                        'Nama Pasien',
                                        'Paket',
                                        'Dilayani Oleh',
                                        'Riset Berikutnya',
                                        'Jabatan',
                                        'Bandage',
                                        'IFAKS',
                                        'Painkiller',
                                        'Harga',
                                        'Bonus (40%)',
                                        'Keterangan',
                                        'Aksi',
                                    ].map(salesTable.heading)}
                                </TableRow>
                            </TableHeader>
                            <TableBody className="divide-y">
                                {salesTable.rows.map((transaction) => {
                                    const waitSeconds = Math.max(
                                        0,
                                        Math.ceil((transaction.available_at_ms - liveServerNow) / 1000),
                                    );
                                    return (
                                        <TableRow key={transaction.id} className="hover:bg-muted/40">
                                            <TableCell className="px-3 py-3">
                                                {transaction.can_edit && <Checkbox  aria-label={`Pilih transaksi ${transaction.id}`} checked={selectedTransactionIds.includes(transaction.id)} onCheckedChange={(event) => setSelectedTransactionIds((ids) => event ? [...new Set([...ids, transaction.id])] : ids.filter((id) => id !== transaction.id))} />}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.created_at}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 font-medium">
                                                {transaction.identity_id ?
                                                    <Button variant="link" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 text-primary underline" onClick={() => setIdentityId(transaction.identity_id)}>{transaction.consumer_name}</Button> : transaction.consumer_name}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">{transaction.package_name}</TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">
                                                <div className="flex items-center gap-3 font-medium"><MedicPortrait name={transaction.medic_name} src={transaction.photo_url} />{transaction.medic_name}</div>
                                            </TableCell>
                                            <TableCell className="min-w-52 px-3 py-3">
                                                {waitSeconds > 0 ? (
                                                    <div>
                                                        <p className="font-medium tabular-nums">
                                                            {formatWait(waitSeconds)}
                                                        </p>
                                                        <p className="text-muted-foreground mt-0.5 text-xs">
                                                            bisa transaksi lagi
                                                        </p>
                                                    </div>
                                                ) : (
                                                    <span className="text-emerald-700 dark:text-emerald-400">
                                                        Bisa transaksi lagi
                                                    </span>
                                                )}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3">
                                                {transaction.medic_position}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(transaction.bandage_count)}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(transaction.ifaks_count)}
                                            </TableCell>
                                            <TableCell className="px-3 py-3 text-right">
                                                {countFormat.format(transaction.painkiller_count)}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 text-right">
                                                {moneyFormat.format(transaction.price)}
                                                {transaction.cooperation_claimed_free && (
                                                    <p className="text-xs text-emerald-700 dark:text-emerald-400">
                                                        Gratis kerja sama · {moneyFormat.format(transaction.original_price)}
                                                    </p>
                                                )}
                                            </TableCell>
                                            <TableCell className="whitespace-nowrap px-3 py-3 text-right">{moneyFormat.format(Math.floor(transaction.price*0.4))}</TableCell>
                                            <TableCell className="max-w-72 px-3 py-3">{transaction.note || '—'}</TableCell>
                                            <TableCell className="px-3 py-2">
                                                {transaction.can_edit ? (
                                                    <div className="flex gap-1">
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon-sm"
                                                            aria-label={`Edit transaksi ${transaction.id}`}
                                                            onClick={() => beginEdit(transaction)}
                                                        >
                                                            <Pencil />
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon-sm"
                                                            aria-label={`Hapus transaksi ${transaction.id}`}
                                                            onClick={() => {
                                                                setDeletingTransaction(transaction);
                                                                deleteForm.reset();
                                                                deleteForm.clearErrors();
                                                            }}
                                                        >
                                                            <Trash2 className="text-destructive" />
                                                        </Button>
                                                    </div>
                                                ) : (
                                                    '—'
                                                )}
                                            </TableCell>
                                        </TableRow>
                                    );
                                })}
                                {salesTable.total === 0 && (
                                    <EmptyRow columns={14} text="Tidak ada transaksi yang cocok dengan filter ini." />
                                )}
                            </TableBody>
                            <tfoot className="bg-muted font-semibold">
                                <TableRow>
                                    <TableCell colSpan={7}>Total hasil filter ({salesTable.total})</TableCell>
                                    {[salesTotals.bandage,salesTotals.ifaks,salesTotals.painkiller].map((n,i)=><TableCell className="text-right" key={i}>{countFormat.format(n)}</TableCell>)}
                                    <TableCell className="text-right">{moneyFormat.format(salesTotals.price)}</TableCell>
                                    <TableCell className="text-right">{moneyFormat.format(salesTotals.bonus)}</TableCell>
                                    <TableCell colSpan={2}/>
                                </TableRow>
                            </tfoot>
                        </Table>
                    </DataTable>
                </main>
                {identityId !== null && <IdentityDetailDialog key={identityId} id={identityId} unit={unit} close={() => setIdentityId(null)} />}
            </AppShell>

            <Dialog open={bulkDeleteOpen} onOpenChange={(open) => !bulkDeleteForm.processing && setBulkDeleteOpen(open)}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Hapus Transaksi Terpilih</DialogTitle>
                        <DialogDescription>
                            {selectedTransactionIds.length} baris terpilih mencakup {selectedCount} transaksi yang akan dihapus. Keterangan wajib dan akan dikirim ke manager.
                        </DialogDescription>
                    </DialogHeader>
                    {selectedCount>500 && <p role="alert">Pilih maksimal 500 transaksi termasuk paket dalam satu kelompok.</p>}
                    <ul className="max-h-36 overflow-auto text-sm">{selectedSales.map(t=><li key={t.id}>{t.created_at} · {t.consumer_name} · {t.package_name} · {moneyFormat.format(t.price)}</li>)}</ul>
                    <form onSubmit={submitBulkDelete} className="space-y-4">
                        <label className="grid gap-2 text-sm font-medium">
                            Keterangan penghapusan
                            <Textarea value={bulkDeleteForm.data.reason} onChange={(event) => bulkDeleteForm.setData('reason', event.target.value)} maxLength={160} minLength={5} required placeholder="Jelaskan alasan penghapusan transaksi" />
                            {bulkDeleteForm.errors.reason && <span className="text-destructive text-xs">{bulkDeleteForm.errors.reason}</span>}
                            {bulkDeleteForm.errors.ids && <span className="text-destructive text-xs">{bulkDeleteForm.errors.ids}</span>}
                        </label>
                        <DialogFooter>
                            <Button type="button" variant="outline" onClick={() => setBulkDeleteOpen(false)} disabled={bulkDeleteForm.processing}>Batal</Button>
                            <Button type="submit" variant="destructive" disabled={bulkDeleteForm.processing || !selectedTransactionIds.length || selectedCount>500}>
                                {bulkDeleteForm.processing ? 'Menghapus…' : 'Hapus transaksi'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog
                open={editingTransaction !== null}
                onOpenChange={(open) => {
                    if (!open && !editForm.processing) setEditingTransaction(null);
                }}
            >
                <DialogContent className="max-h-[90vh] max-w-3xl overflow-y-auto">
                    <DialogHeader>
                        <DialogTitle>Perbarui Transaksi Farmasi</DialogTitle>
                        <DialogDescription>
                            Perubahan dicatat di Aktivitas dan notifikasi manager. Keterangan perubahan wajib diisi.
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitEdit} className="space-y-4">
                        <label className="grid gap-2 text-sm font-medium">
                            Citizen ID Konsumen
                            <Input
                                value={editForm.data.consumer_name}
                                onChange={(event) =>
                                    editForm.setData('consumer_name', normalizeCitizenId(event.target.value))
                                }
                                placeholder="Contoh RH39IQLC"
                                pattern="[A-Z0-9]{6,20}"
                            />
                            {editForm.errors.consumer_name && (
                                <span className="text-destructive text-xs">{editForm.errors.consumer_name}</span>
                            )}
                        </label>
                        <label className="grid gap-2 text-sm font-medium">
                            Paket
                            <PackagePicker
                                label={'Paket'}
                                packages={form_packages}
                                category="bundle"
                                value={String(editForm.data.package_mode === 'custom' ? 'custom' : (editForm.data.package_main ?? ''))}
                                onValueChange={(value) => {
                                    if (value === 'custom')
                                        editForm.setData((data) => ({
                                            ...data,
                                            package_mode: 'custom',
                                            package_main: null,
                                        }));
                                    else
                                        editForm.setData((data) => ({
                                            ...data,
                                            package_mode: 'bundle',
                                            package_main: value ? Number(value) : null,
                                        }));
                                }}
                            />
                        </label>
                        {editForm.data.package_mode === 'custom' && (
                            <div className="grid gap-3 sm:grid-cols-3">
                                {(
                                    [
                                        ['package_bandage', 'Paket Bandage', 'bandage'],
                                        ['package_ifaks', 'Paket IFAKS', 'ifaks'],
                                        ['package_painkiller', 'Paket Painkiller', 'painkiller'],
                                    ] as const
                                ).map(([field, label, category]) => (
                                    <label key={field} className="grid gap-2 text-sm font-medium">
                                        {label}
                                        <PackagePicker
                                            label={label}
                                            packages={form_packages}
                                            category={category}
                                            value={String(editForm.data[field] ?? '')}
                                            onValueChange={(value) =>
                                                editForm.setData(
                                                    field,
                                                    value ? Number(value) : null,
                                                )
                                            }
                                        />
                                    </label>
                                ))}
                            </div>
                        )}
                        <label className="grid gap-2 text-sm font-medium">
                            Keterangan transaksi (opsional)
                            <Textarea
                                value={editForm.data.keterangan}
                                onChange={(event) => editForm.setData('keterangan', event.target.value)}
                                maxLength={500}
                            />
                        </label>
                        <label className="grid gap-2 text-sm font-medium">
                            Keterangan perubahan (wajib, akan dikirim ke manager)
                            <Textarea
                                value={editForm.data.reason}
                                onChange={(event) => editForm.setData('reason', event.target.value)}
                                maxLength={160}
                                required
                                placeholder="Jelaskan alasan perubahan transaksi"
                            />
                            {editForm.errors.reason && (
                                <span className="text-destructive text-xs">{editForm.errors.reason}</span>
                            )}
                        </label>
                        {editForm.errors.package_mode && (
                            <p className="text-destructive text-sm">{editForm.errors.package_mode}</p>
                        )}
                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => setEditingTransaction(null)}
                                disabled={editForm.processing}
                            >
                                Batal
                            </Button>
                            <Button type="submit" disabled={editForm.processing}>
                                {editForm.processing ? 'Menyimpan…' : 'Simpan Perubahan'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog
                open={deletingTransaction !== null}
                onOpenChange={(open) => {
                    if (!open && !deleteForm.processing) setDeletingTransaction(null);
                }}
            >
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Hapus Transaksi Farmasi</DialogTitle>
                        <DialogDescription>
                            Penghapusan dicatat permanen pada Aktivitas dan keterangan dikirim ke manager.
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitDelete} className="space-y-4">
                        <p className="text-sm">
                            {deletingTransaction?.consumer_name} · {deletingTransaction?.package_name} ·{' '}
                            {deletingTransaction ? moneyFormat.format(deletingTransaction.price) : ''}
                        </p>
                        <label className="grid gap-2 text-sm font-medium">
                            Keterangan penghapusan (wajib, akan dikirim ke manager)
                            <Textarea
                                value={deleteForm.data.reason}
                                onChange={(event) => deleteForm.setData('reason', event.target.value)}
                                maxLength={160}
                                required
                                placeholder="Jelaskan alasan penghapusan transaksi"
                            />
                            {deleteForm.errors.reason && (
                                <span className="text-destructive text-xs">{deleteForm.errors.reason}</span>
                            )}
                        </label>
                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => setDeletingTransaction(null)}
                                disabled={deleteForm.processing}
                            >
                                Batal
                            </Button>
                            <Button type="submit" variant="destructive" disabled={deleteForm.processing}>
                                {deleteForm.processing ? 'Menghapus…' : 'Hapus Transaksi'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={presenceDialogOpen} onOpenChange={(open) => !presenceBusy && setPresenceDialogOpen(open)}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>{targetPresenceStatus === 'online' ? 'Mulai Sesi Farmasi' : 'Akhiri Sesi Farmasi'}</DialogTitle>
                        <DialogDescription>
                            {targetPresenceStatus === 'online'
                                ? 'Anda akan tampil sebagai medis online. Sesi berakhir otomatis saat batas waktu jaga tercapai.'
                                : 'Sesi kerja Anda akan ditutup dan durasinya disimpan pada rekap duty.'}
                        </DialogDescription>
                    </DialogHeader>
                    <DialogFooter>
                        <Button type="button" variant="outline" onClick={() => setPresenceDialogOpen(false)} disabled={presenceBusy}>
                            Batal
                        </Button>
                        <Button type="button" onClick={submitPresenceChange} disabled={presenceBusy}>
                            {presenceBusy ? 'Memproses…' : targetPresenceStatus === 'online' ? 'Mulai Online' : 'Akhiri Sesi'}
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>

            <Dialog
                open={forcingOfflineMedic !== null}
                onOpenChange={(open) => {
                    if (!open && !forceOfflineForm.processing) setForcingOfflineMedic(null);
                }}
            >
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Force Offline Medis</DialogTitle>
                        <DialogDescription>
                            Akhiri sesi {forcingOfflineMedic?.full_name ?? 'medis'} dan catat alasannya pada audit duty.
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitForceOffline} className="space-y-4">
                        <label className="grid gap-2 text-sm font-medium">
                            Alasan force offline (wajib)
                            <Textarea
                                value={forceOfflineForm.data.reason}
                                onChange={(event) => forceOfflineForm.setData('reason', event.target.value)}
                                maxLength={160}
                                minLength={5}
                                required
                                placeholder="Contoh: medis tidak berada di tempat jaga"
                            />
                            {forceOfflineForm.errors.reason && (
                                <span className="text-destructive text-xs">{forceOfflineForm.errors.reason}</span>
                            )}
                        </label>
                        <DialogFooter>
                            <Button type="button" variant="outline" onClick={() => setForcingOfflineMedic(null)} disabled={forceOfflineForm.processing}>
                                Batal
                            </Button>
                            <Button type="submit" variant="destructive" disabled={forceOfflineForm.processing}>
                                {forceOfflineForm.processing ? 'Memproses…' : 'Force Offline'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={dutyWarningOpen} onOpenChange={setDutyWarningOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Waktu jaga hampir berakhir</DialogTitle>
                        <DialogDescription>
                            Sisa waktu jaga {durationLabel(dutyRemaining)}. Status Anda akan otomatis offline saat batas waktu tercapai.
                        </DialogDescription>
                    </DialogHeader>
                    <DialogFooter>
                        <Button type="button" onClick={() => setDutyWarningOpen(false)}>Mengerti</Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
            <Dialog open={settingsDialogOpen} onOpenChange={(open) => !settingsForm.processing && setSettingsDialogOpen(open)}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>Pengaturan Medis Online</DialogTitle>
                        <DialogDescription>Online diperbarui otomatis. Auto offline idle default 3 menit; batas maksimal jaga tetap pengaturan terpisah.</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitPresenceSettings} className="space-y-4">
                        <label className="grid gap-2 text-sm font-medium">
                            Maksimal medis online <span className="text-muted-foreground font-normal">0 = tanpa batas</span>
                            <Input type="number" min={0} max={500} value={settingsForm.data.max_online_medics} onChange={(event) => settingsForm.setData('max_online_medics', Number(event.target.value))} />
                        </label>
                        <label className="grid gap-2 text-sm font-medium">
                            Maksimal durasi jaga (menit) <span className="text-muted-foreground font-normal">0 = tanpa batas</span>
                            <Input type="number" min={0} max={1440} value={settingsForm.data.max_duty_minutes} onChange={(event) => settingsForm.setData('max_duty_minutes', Number(event.target.value))} />
                        </label>
                        <label className="grid gap-2 text-sm font-medium">
                            Auto offline jika tidak aktif (menit) <span className="text-muted-foreground font-normal">Default 3 menit</span>
                            <Input type="number" min={1} max={1440} value={settingsForm.data.auto_offline_minutes} onChange={(event) => settingsForm.setData('auto_offline_minutes', Number(event.target.value))} />
                        </label>
                        <label className="grid gap-2 text-sm font-medium">
                            Cooldown setelah sesi (menit)
                            <Input type="number" min={0} max={1440} value={settingsForm.data.cooldown_minutes} onChange={(event) => settingsForm.setData('cooldown_minutes', Number(event.target.value))} />
                        </label>
                        <DialogFooter>
                            <Button type="button" variant="outline" onClick={() => setSettingsDialogOpen(false)} disabled={settingsForm.processing}>Batal</Button>
                            <Button type="submit" disabled={settingsForm.processing}>{settingsForm.processing ? 'Menyimpan…' : 'Simpan Pengaturan'}</Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={identityScanOpen} onOpenChange={open => { if (!identitySaving && !open) dismissScanner(); }}>
                <DialogContent className="max-h-[calc(100dvh-1rem)] w-[calc(100vw-1rem)] min-w-0 max-w-[calc(100vw-1rem)] gap-4 overflow-y-auto p-4 sm:max-h-[calc(100dvh-2rem)] sm:w-full sm:max-w-2xl sm:gap-6 sm:p-6">
                    <DialogHeader>
                        <DialogTitle>{fullScanner ? 'Pemindai identitas lengkap' : 'Scan Identitas'}</DialogTitle>
                        <DialogDescription className="break-words">Ambil foto kartu identitas dengan kamera atau pilih gambar dari perangkat. Periksa hasil scan sebelum melanjutkan.</DialogDescription>
                    </DialogHeader>
                    {fullScanner ? <>
                        <IdentityScannerForm initialImage={identityImage} onSaving={setIdentitySaving} onUse={citizen => {
                            if (!/^[A-Z0-9]{6,20}$/.test(citizen)) {
                                setIdentityOcrError('Citizen ID tersimpan tidak sesuai format transaksi farmasi.');
                                return;
                            }
                            selectBuyer(citizen);
                            dismissScanner();
                        }} />
                        {identityOcrError && <p role="alert" className="text-destructive text-sm">{identityOcrError}</p>}
                        <DialogFooter><Button variant="outline" disabled={identitySaving} onClick={() => setFullScanner(false)}>Kembali ke scan cepat</Button></DialogFooter>
                    </> : <>
                    <div className="min-w-0 space-y-4">
                        <div className="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
                        <FileUploadCompact
                            maxFiles={1}
                            maxSize={8 * 1024 * 1024}
                            accept="image/jpeg,image/png,image/webp"
                            multiple={false}
                            buttonLabel="Pilih dari perangkat"
                            emptyText="JPG, PNG, atau WebP (maks 8 MB)"
                            onFilesChange={(files) => {
                                const file = files[0]?.file;
                                cancelOcr();
                                setIdentityImage(file instanceof File ? file : null);
                                setIdentityOcrResult(null);
                                setIdentityOcrError(null);
                            }}
                        />
                            <div className="flex min-w-0 items-center gap-2 rounded-lg border border-dashed p-3">
                                <Button
                                    type="button"
                                    variant="outline"
                                    className="w-full min-w-0"
                                    onClick={startIdentityCamera}
                                    disabled={identityCameraStarting || identityCameraOpen || identityOcrBusy}
                                >
                                    <Camera className="size-4 shrink-0" />
                                    <span className="truncate">{identityCameraStarting ? 'Menyiapkan kamera…' : 'Buka kamera'}</span>
                                </Button>
                            </div>
                        </div>
                        {identityCameraOpen && <div className="min-w-0 space-y-3 rounded-xl border p-3">
                            <video
                                ref={identityCameraVideo}
                                autoPlay
                                muted
                                playsInline
                                className="max-h-[45dvh] w-full rounded-lg bg-black object-contain"
                                aria-label="Pratinjau kamera identitas"
                            />
                            <div className="grid grid-cols-2 gap-2">
                                <Button type="button" variant="outline" onClick={closeIdentityCamera}>Batal</Button>
                                <Button type="button" onClick={captureIdentityPhoto}>Ambil foto</Button>
                            </div>
                        </div>}
                        {identityCameraError && <p role="alert" className="text-destructive text-sm">{identityCameraError}</p>}
                        {identityImage && !identityCameraOpen && <IdentityPhotoPreview image={identityImage} />}
                        {identityImage && <p className="text-muted-foreground min-w-0 break-all text-xs">Foto dipilih: {identityImage.name}</p>}
                        {identityOcrError && <p role="alert" className="text-destructive text-sm">{identityOcrError}</p>}
                        {identityOcrResult && <div className="space-y-2 rounded-xl border p-3">
                            <p className="font-medium">{identityOcrResult.message}</p>
                            <p className="text-sm">Nama: {identityOcrResult.name || 'Belum terbaca'}</p>
                            <p className="text-sm">Citizen ID: {identityOcrResult.citizen_id || 'Belum terbaca'}</p>
                            {identityOcrResult.dob && <p className="text-sm">Tanggal lahir: {identityOcrResult.dob}</p>}
                            {identityOcrResult.sex && <p className="text-sm">Jenis kelamin: {identityOcrResult.sex === 'M' ? 'Pria' : 'Perempuan'}</p>}
                            {identityOcrResult.nationality && <p className="text-sm">Kewarganegaraan: {identityOcrResult.nationality}</p>}
                            {identityOcrResult.raw_text && <details className="text-sm">
                                <summary className="cursor-pointer font-medium">Teks hasil OCR</summary>
                                <pre className="bg-muted mt-2 max-h-40 overflow-auto whitespace-pre-wrap rounded-lg p-3 text-xs">{identityOcrResult.raw_text}</pre>
                            </details>}
                        </div>}
                    </div>
                    <DialogFooter>
                        <Button type="button" variant="link" disabled={identityOcrBusy || identityCameraStarting}
                            onClick={() => { closeIdentityCamera(); setIdentityOcrError(null); setFullScanner(true); }}>Pemindai identitas lengkap</Button>
                        <Button type="button" variant="outline" onClick={dismissScanner}>Tutup</Button>
                        <Button type="button" onClick={scanIdentity} disabled={!identityImage || identityOcrBusy || identityCameraOpen || identityCameraStarting}>
                            {identityOcrBusy ? 'Memproses gambar…' : 'Periksa dan isi Citizen ID'}
                        </Button>
                    </DialogFooter>
                    </>}
                </DialogContent>
            </Dialog>
        </>
    );
}

function SummaryCard({
    label,
    value,
    detail,
    icon,
}: {
    label: string;
    value: string;
    detail?: string;
    icon: ReactNode;
}) {
    return (
        <div className="min-w-0 space-y-2">
            <p className="text-muted-foreground flex items-center gap-2 text-xs font-medium sm:text-sm">
                <span aria-hidden className="text-primary dark:text-foreground shrink-0 [&_svg]:size-4">{icon}</span>
                {label}
            </p>
            <p className="text-lg font-semibold tracking-tight tabular-nums [overflow-wrap:anywhere] sm:text-2xl">{value}</p>
            {detail && <p className="text-muted-foreground text-xs">{detail}</p>}
        </div>
    );
}

function OnlineStat({ label, value }: { label: string; value: string }) {
    return (
        <div className="rounded-xl bg-muted/50 px-3 py-2">
            <p className="text-muted-foreground text-[10px]">{label}</p>
            <p className="mt-1 text-xs font-semibold">{value}</p>
        </div>
    );
}

function activityDescription(activity: { activity_type: string; description: string }) {
    if (activity.activity_type === 'online' && activity.description.endsWith(' mulai sesi online farmasi.')) {
        return 'Mulai bertugas di farmasi';
    }
    if (activity.activity_type === 'offline' && activity.description.endsWith(' mengakhiri sesi online farmasi.')) {
        return 'Selesai bertugas';
    }
    return activity.description;
}

function activityIcon(type: string) {
    const labels: Record<string, string> = {
        transaction: 'TRX',
        online: 'ON',
        offline: 'OFF',
        force_offline: 'FORCE',
        delete: 'DEL',
        update: 'EDIT',
        medical_record: 'RM',
        medical_service: 'EMS',
    };
    return labels[type] ?? 'LOG';
}

function durationLabel(seconds: number) {
    const safeSeconds = Math.max(0, Math.floor(seconds));
    const days = Math.floor(safeSeconds / 86_400);
    const hours = Math.floor((safeSeconds % 86_400) / 3_600);
    const minutes = Math.floor((safeSeconds % 3_600) / 60);
    const remainingSeconds = safeSeconds % 60;
    if (days) return `${days}h ${hours}j`;
    if (hours) return `${hours}j ${minutes}m`;
    if (minutes) return `${minutes}m ${remainingSeconds}d`;
    return `${remainingSeconds}d`;
}

function DataTable({ title, subtitle, children }: { title: string; subtitle: string; children: ReactNode }) {
    return (
        <Frame className="min-w-0 overflow-hidden">
            <FrameHeader className="block px-4 py-3">
                <h2 className="font-semibold">{title}</h2>
                <p className="text-muted-foreground mt-1 text-sm">{subtitle}</p>
            </FrameHeader>
            <FramePanel className="overflow-x-auto p-0">{children}</FramePanel>
        </Frame>
    );
}

function EmptyRow({ columns, text }: { columns: number; text: string }) {
    return (
        <TableRow>
            <TableCell colSpan={columns} className="text-muted-foreground px-4 py-12 text-center">
                {text}
            </TableCell>
        </TableRow>
    );
}

function PackagePicker({ label, packages, category, value, onValueChange, invalid }: {
    label: string;
    packages: PackageOption[];
    category: string;
    value: string;
    onValueChange: (value: string) => void;
    invalid?: boolean;
}) {
    const bundle = category === 'bundle';
    const matching = packages.filter(item => item.category === category);
    const selected = matching.find(item => String(item.id) === value);
    const reference = selected ?? matching.at(-1);
    const quantity = reference ? reference.bandage_qty + reference.ifaks_qty + reference.painkiller_qty : 0;
    const options = [
        { value: '', label: bundle ? 'Pilih paket combo' : 'Tidak dipilih' },
        ...matching.map(item => ({
            value: String(item.id), label: item.name + ' (' + moneyFormat.format(item.price) + ')',
        })),
        ...(bundle ? [{ value: 'custom', label: 'Paket Custom' }] : []),
    ];
    return (
        <><Select items={options} value={value} onValueChange={next => onValueChange(next ?? '')}>
            <SelectTrigger aria-label={label} aria-invalid={invalid} className="w-full min-w-0">
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                {options.map(option => <SelectItem key={option.value} value={option.value}>{option.label}</SelectItem>)}
            </SelectContent>
        </Select>
        {!bundle && reference && quantity > 0 && <span className="text-muted-foreground text-xs font-normal">
            Harga satuan {moneyFormat.format(Math.floor(reference.price / quantity))}/pcs
            {selected && ' · ' + quantity + ' pcs'}
        </span>}</>
    );
}
