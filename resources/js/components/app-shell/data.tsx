import { type ReactNode } from "react"

import { IconPlaceholder } from "@/components/icon-placeholder"

// ── Types ──

export type NavChild = {
  id: string
  label: string
  href?: string
  isActive?: boolean
}

export type NavItem = {
  id: string
  label: string
  icon: ReactNode
  href?: string
  isActive?: boolean
  children?: NavChild[]
}

export type Workspace = {
  id: string
  name: string
  tier?: string
  imageUrl?: string
}

export type Project = {
  id: string
  name: string
  progress: number
  color: string
}

export type ItemAction = {
  id: string
  label: string
  icon: ReactNode
  destructive: boolean
}

// ── Workspaces ──

export const WORKSPACES: Workspace[] = [
  {
    id: "claude",
    name: "Claude",
    tier: "Enterprise",
    imageUrl: "https://github.com/claude.png",
  },
  {
    id: "vercel",
    name: "Vercel",
    tier: "Pro",
    imageUrl: "https://github.com/vercel.png",
  },
  {
    id: "openai",
    name: "OpenAI",
    tier: "Team",
    imageUrl: "https://github.com/openai.png",
  },
]

// ── Nav Main ──

export const NAV_MAIN: NavItem[] = [
  {
    id: "dashboard",
    label: "Dashboard",
    href: "/dashboard",
    icon: (
      <IconPlaceholder
        lucide="LayoutDashboardIcon"
        tabler="IconLayoutDashboard"
        hugeicons="DashboardSquare02Icon"
        phosphor="LayoutIcon"
        remixicon="RiDashboardLine"
        aria-hidden="true"
      />
    ),
  },
  { id: "documents", label: "Dokumen",
    icon: <IconPlaceholder lucide="FileTextIcon" tabler="IconFileText" hugeicons="File02Icon" phosphor="FileTextIcon" remixicon="RiFileTextLine" aria-hidden="true" />,
    children: [
      { id: "document-library", label: "Dokumen", href: "/dashboard/documents" },
      { id: "document-management", label: "Kelola Dokumen", href: "/dashboard/document-management" },
    ] },
  {
    id: "medical-directory",
    label: "Daftar Medis Roxwood",
    href: "/dashboard/medical-directory",
    icon: (
      <IconPlaceholder
        lucide="StethoscopeIcon"
        tabler="IconStethoscope"
        hugeicons="Stethoscope02Icon"
        phosphor="StethoscopeIcon"
        remixicon="RiFirstAidKitLine"
        aria-hidden="true"
      />
    ),
  },
  {
    id: "police-partnership",
    label: "Kerja Sama Police",
    icon: (
      <IconPlaceholder
        lucide="ShieldPlusIcon"
        tabler="IconShieldPlus"
        hugeicons="Shield01Icon"
        phosphor="ShieldPlusIcon"
        remixicon="RiShieldLine"
        aria-hidden="true"
      />
    ),
    children: [
      { id: "police-partnership-entry", label: "Kerja Sama Police", href: "/dashboard/police-partnership" },
      { id: "police-partnership-recap", label: "Rekap Police", href: "/dashboard/police-partnership/recap" },
    ],
  },
  {
    id: "human-resource", label: "Human Resource",
    icon: <IconPlaceholder lucide="UsersIcon" tabler="IconUsers" hugeicons="UserGroupIcon"
      phosphor="UsersIcon" remixicon="RiGroupLine" aria-hidden="true" />,
    children: [
      { id: "user-management", label: "Manajemen User", href: "/dashboard/user-management" },
      { id: "user-validations", label: "Validasi", href: "/dashboard/user-validations" },
      { id: "leave-monitoring", label: "Tracking Cuti & Resign", href: "/dashboard/leave-monitoring" },
      { id: "leave-history", label: "History Cuti & Resign", href: "/dashboard/leave-history" },
    ],
  },
  {
    id: "general-affairs", label: "General Affair",
    icon: <IconPlaceholder lucide="Building2Icon" tabler="IconBuilding" hugeicons="Building01Icon"
      phosphor="BuildingsIcon" remixicon="RiBuildingLine" aria-hidden="true" />,
    children: [{ id: "cooperation-settings", label: "Setting Kerjasama", href: "/dashboard/cooperation-settings" },
      { id: "cooperation-history", label: "History Paket Gratis", href: "/dashboard/cooperation-history" },
      { id: "cooperation-inputs", label: "Input Kerja Sama", href: "/dashboard/cooperation-inputs" },
      { id: "ocr-api-status", label: "Status OCR API", href: "/dashboard/ocr-api-status" }],
  },
  {
    id: "pharmacy",
    label: "Farmasi",
    icon: (
      <IconPlaceholder
        lucide="PillIcon"
        tabler="IconPill"
        hugeicons="Medicine01Icon"
        phosphor="PillIcon"
        remixicon="RiCapsuleLine"
        aria-hidden="true"
      />
    ),
    children: [
      { id: "pharmacy-billing-audit", label: "Audit Billing Farmasi", href: "/dashboard/pharmacy-billing-audit" },
      { id: "pharmacy-summary", label: "Rekap Farmasi", href: "/dashboard/pharmacy-summary" },
      { id: "pharmacy-packages", label: "Regulasi Farmasi", href: "/dashboard/pharmacy-packages" },
      { id: "consumers", label: "Konsumen", href: "/dashboard/consumers" },
      { id: "consumer-blacklist", label: "Blacklist Nama", href: "/dashboard/consumer-blacklist" },
      { id: "medical-ranking", label: "Ranking", href: "/dashboard/medical-ranking" },
    ],
  },
  {
    id: "announcements", label: "Kelola Pengumuman", href: "/dashboard/announcements",
    icon: <IconPlaceholder lucide="MegaphoneIcon" tabler="IconSpeakerphone" hugeicons="Megaphone01Icon"
      phosphor="MegaphoneIcon" remixicon="RiMegaphoneLine" aria-hidden="true" />,
  },
  {
    id: "event-registration", label: "Event", href: "/dashboard/event-registration",
    icon: <IconPlaceholder lucide="CalendarDaysIcon" tabler="IconCalendar" hugeicons="Calendar03Icon"
      phosphor="CalendarBlankIcon" remixicon="RiCalendarEventLine" aria-hidden="true" />,
  },
  {
    id: "events", label: "Manajemen Event", href: "/dashboard/events",
    icon: <IconPlaceholder lucide="CalendarDaysIcon" tabler="IconCalendar" hugeicons="Calendar03Icon"
      phosphor="CalendarBlankIcon" remixicon="RiCalendarEventLine" aria-hidden="true" />,
  },
  {
    id: "disciplinary", label: "Disciplinary Committee",
    icon: <IconPlaceholder lucide="ClipboardListIcon" tabler="IconClipboardList" hugeicons="Task01Icon"
      phosphor="ClipboardTextIcon" remixicon="RiFileListLine" aria-hidden="true" />,
    children: [
      { id: "disciplinary-monitor", label: "Point Pelanggaran Saya", href: "/dashboard/disciplinary-monitor" },
      { id: "disciplinary-indications", label: "Point Pelanggaran", href: "/dashboard/disciplinary-indications" },
      { id: "disciplinary-cases", label: "Disciplinary Cases", href: "/dashboard/disciplinary-cases" },
      { id: "warning-letters", label: "Surat Peringatan", href: "/dashboard/warning-letters" },
      { id: "reduction-requests", label: "Pengajuan Pengurangan Poin", href: "/dashboard/reduction-requests" },
      { id: "reduction-settings", label: "Nilai Otomatis Rekam Medis", href: "/dashboard/reduction-settings" },
      { id: "missing-profiles", label: "Konsumen Tanpa Profil", href: "/dashboard/consumers/missing-profiles" },
      { id: "reduction-reviews", label: "Validasi Pengurangan Poin", href: "/dashboard/reduction-reviews" },
    ],
  },
  {
    id: "forensic", label: "Forensic",
    icon: <IconPlaceholder lucide="ShieldCheckIcon" tabler="IconShieldCheck" hugeicons="Shield01Icon" phosphor="ShieldCheckIcon" remixicon="RiShieldCheckLine" aria-hidden="true" />,
    children: [
      { id: "forensic-medics", label: "List Medis", href: "/dashboard/forensic-medics" },
      { id: "forensic-medical", label: "Rekam Medis Private", href: "/dashboard/forensic/medical" },
      { id: "forensic-patients", label: "Data Pasien Private", href: "/dashboard/forensic/patients" },
      { id: "forensic-visum", label: "Hasil Visum", href: "/dashboard/forensic/visum" },
      { id: "forensic-archive", label: "Arsip Forensic", href: "/dashboard/forensic/archive" },
      { id: "forensic-access", label: "Kelola Akses", href: "/dashboard/forensic-access" },
    ],
  },
  {
    id: "operations", label: "Pengelolaan Sistem",
    icon: <IconPlaceholder lucide="ServerIcon" tabler="IconServer" hugeicons="Server01Icon" phosphor="StackIcon" remixicon="RiServerLine" aria-hidden="true" />,
    children: [
      { id: "api-controls", label: "Pengaturan API", href: "/dashboard/api-controls" },
      { id: "deployment-monitoring", label: "Status Deployment", href: "/dashboard/deployment-monitoring" },
      { id: "storage-audit", label: "Audit Storage", href: "/dashboard/storage-audit" },
      { id: "database-tools", label: "Impor & Ekspor Database", href: "/dashboard/database-tools" },
    ],
  },
  {
    id: "roxy", label: "Roxy AI",
    icon: <IconPlaceholder lucide="BotIcon" tabler="IconRobot" hugeicons="AiBrain01Icon" phosphor="RobotIcon" remixicon="RiRobotLine" aria-hidden="true" />,
    children: [
      { id: "roxy-chat", label: "Chat Roxy", href: "/dashboard/roxy-chat" },
      { id: "roxy-knowledge", label: "Basis Pengetahuan Roxy", href: "/dashboard/roxy-knowledge" },
      { id: "roxy-corrections", label: "Koreksi Jawaban Roxy", href: "/dashboard/roxy-corrections" },
      { id: "roxy-monitoring", label: "Monitoring Roxy", href: "/dashboard/roxy-monitoring" },
      { id: "ai-usage", label: "Riwayat Pemakaian AI", href: "/dashboard/ai-usage" },
      { id: "ai-settings", label: "Setting AI", href: "/dashboard/ai-settings" },
    ],
  },
  {
    id: "letters", label: "Surat Menyurat",
    icon: <IconPlaceholder lucide="MailIcon" tabler="IconMail" hugeicons="Mail01Icon" phosphor="EnvelopeIcon" remixicon="RiMailLine" aria-hidden="true" />,
    children: [
      { id: "letter-registry", label: "Surat & Notulen", href: "/dashboard/letter-registry" },
      { id: "letter-monitoring", label: "Monitoring Surat", href: "/dashboard/letter-monitoring" },
    ],
  },
  {
    id: "secretary", label: "Sekretaris",
    icon: <IconPlaceholder lucide="FileTextIcon" tabler="IconFileText" hugeicons="File02Icon" phosphor="FileTextIcon" remixicon="RiFileTextLine" aria-hidden="true" />,
    children: [
      { id: "secretary-files", label: "Data File Divisi", href: "/dashboard/secretary/files" },
      { id: "secretary-visits", label: "Agenda Kunjungan Divisi", href: "/dashboard/secretary/visits" },
      { id: "secretary-coordination", label: "Koordinasi Internal Divisi", href: "/dashboard/secretary/coordination" },
      { id: "secretary-confidential", label: "Rekap Surat Rahasia", href: "/dashboard/secretary/confidential" },
    ],
  },
  {
    id: "promotion", label: "Pengembangan Karier",
    icon: <IconPlaceholder lucide="TrendingUpIcon" tabler="IconTrendingUp" hugeicons="ChartIncreaseIcon"
      phosphor="TrendUpIcon" remixicon="RiStockLine" aria-hidden="true" />,
    children: [
      { id: "salaries", label: "Gaji", href: "/dashboard/salaries" },
      { id: "leave-requests", label: "Pengajuan Cuti & Resign", href: "/dashboard/leave-requests" },
      { id: "specialist-assessments", label: "Penilaian Layak Naik Jabatan", href: "/dashboard/specialist-assessments" },
      { id: "specialist-authorizations", label: "Otorisasi Medis Spesialis", href: "/dashboard/specialist-authorizations" },
      { id: "specialist-operations", label: "Rekap Operasi Medis", href: "/dashboard/specialist-operations" },
      { id: "specialist-medics", label: "List Medis", href: "/dashboard/specialist-medics" },
      { id: "dispatcher", label: "Dispatcher", href: "/dashboard/dispatcher" },
      { id: "dispatcher-monitoring", label: "Monitoring Dispatcher", href: "/dashboard/dispatcher-monitoring" },
      { id: "training-groups", label: "Generator Kelompok", href: "/dashboard/training-groups" },
      { id: "specialist-training", label: "Rekap Pelatihan Medis", href: "/dashboard/specialist-training" },
      { id: "recruitment-candidates", label: "Calon Kandidat", href: "/dashboard/candidates" },
      { id: "assistant-manager-candidates", label: "Calon Asisten Manager", href: "/dashboard/assistant-manager-candidates" },
      { id: "promotion-requests", label: "Pengajuan Jabatan", href: "/dashboard/promotion-requests" },
      { id: "promotion-reviews", label: "Review Jabatan", href: "/dashboard/promotion-reviews" },
      { id: "promotion-requirements", label: "Syarat Jabatan", href: "/dashboard/promotion-requirements" },
    ],
  },
  {
    id: "reimbursements", label: "Reimbursement", href: "/dashboard/reimbursements",
    icon: <IconPlaceholder lucide="ReceiptTextIcon" tabler="IconReceipt" hugeicons="Invoice01Icon"
      phosphor="ReceiptIcon" remixicon="RiBillLine" aria-hidden="true" />,
  },
  {
    id: "attendance",
    label: "Absensi",
    icon: <IconPlaceholder lucide="CalendarClockIcon" tabler="IconCalendarTime" hugeicons="Calendar03Icon"
      phosphor="CalendarBlankIcon" remixicon="RiCalendarEventLine" aria-hidden="true" />,
    children: [
      { id: "web-work-hours", label: "Jam Kerja Web", href: "/dashboard/web-work-hours" },
      { id: "attendance-report", label: "Laporan Absensi", href: "/dashboard/attendance-report" },
    ],
  },
  {
    id: "restaurant",
    label: "Restoran",
    icon: (
      <IconPlaceholder lucide="UtensilsIcon" tabler="IconToolsKitchen2" hugeicons="Restaurant01Icon"
        phosphor="ForkKnifeIcon" remixicon="RiRestaurantLine" aria-hidden="true" />
    ),
    children: [
      { id: "restaurant-consumptions", label: "Konsumsi Restoran", href: "/dashboard/restaurant-consumptions" },
      { id: "restaurant-settings", label: "Manajemen Konsumsi", href: "/dashboard/restaurant-settings" },
    ],
  },
  {
    id: "register",
    label: "Sertifikat Heli",
    icon: (
      <IconPlaceholder
        lucide="ClipboardPlusIcon"
        tabler="IconClipboardPlus"
        hugeicons="Certificate01Icon"
        phosphor="CertificateIcon"
        remixicon="RiPassValidLine"
        aria-hidden="true"
      />
    ),
    children: [
      { id: "heli-certificates", label: "List Sertifikat Heli", href: "/dashboard/heli-certificates" },
      { id: "heli-certificate-registration", label: "Pendaftaran Sertifikat Heli", href: "/dashboard/heli-certificate-registration" },
    ],
  },
  {
    id: "medical",
    label: "Medis",
    icon: (
      <IconPlaceholder
        lucide="StethoscopeIcon"
        tabler="IconStethoscope"
        hugeicons="Stethoscope02Icon"
        phosphor="StethoscopeIcon"
        remixicon="RiFirstAidKitLine"
        aria-hidden="true"
      />
    ),
    children: [
      { id: "plastic-surgeries", label: "Operasi Plastik", href: "/dashboard/plastic-surgeries" },
      { id: "medical-services", label: "Layanan Medis", href: "/dashboard/medical-services" },
      { id: "medical-documents", label: "Input Dokumen Medis", href: "/dashboard/medical-documents" },
      { id: "medical-center-monitoring", label: "Monitoring Rekam Medis GET", href: "/dashboard/medical-center-monitoring" },
      { id: "medical-records", label: "Rekam Medis", href: "/dashboard/medical-records" },
      { id: "hospital-regulations", label: "Regulasi Roxwood Hospital", href: "/dashboard/hospital-regulations" },
      { id: "medical-regulations", label: "Regulasi Medis", href: "/dashboard/medical-regulations" },
    ],
  },
]

export function visibleNavigation(hidden: readonly string[] = [], hospital = "roxwood"): NavItem[] {
  const excluded = new Set(hidden)
  if (excluded.has("consumers")) excluded.add("missing-profiles")
  const localLabel = <T extends NavChild>(item: T) => hospital === "alta" && item.label.includes("Roxwood")
    ? { ...item, label: item.label.replace("Roxwood", "Alta") } : item
  return NAV_MAIN.filter(item => !excluded.has(item.id))
    .map(item => item.children
      ? { ...item, children: item.children.filter(child => !excluded.has(child.id)).map(localLabel) }
      : localLabel(item))
    .filter(item => !item.children || item.children.length > 0)
}

export function currentMenu(items: NavItem[], url: string) {
  const path = url.split(/[?#]/)[0].replace(/\/$/, "")
  return items.flatMap(item => item.children ?? [item])
    .filter(item => item.href && (path === item.href || (item.href !== "/dashboard" && path.startsWith(item.href + "/"))))
    .sort((a, b) => (b.href?.length ?? 0) - (a.href?.length ?? 0))[0]
}

// ── Active Projects ──

export const ACTIVE_PROJECTS: Project[] = [
  {
    id: "design-sys",
    name: "Design System",
    progress: 72,
    color: "stroke-blue-500",
  },
  {
    id: "api-int",
    name: "API Integration",
    progress: 45,
    color: "stroke-violet-500",
  },
  {
    id: "mobile-app",
    name: "Mobile App",
    progress: 88,
    color: "stroke-emerald-500",
  },
  {
    id: "analytics",
    name: "Analytics Dashboard",
    progress: 30,
    color: "stroke-orange-500",
  },
  {
    id: "auth-mod",
    name: "Auth Module",
    progress: 60,
    color: "stroke-rose-500",
  },
]

// ── Item Actions ──

export const ITEM_ACTIONS: ItemAction[] = [
  {
    id: "open",
    label: "Open Project",
    icon: (
      <IconPlaceholder
        lucide="ExternalLinkIcon"
        tabler="IconExternalLink"
        hugeicons="LinkSquare01Icon"
        phosphor="ArrowSquareOutIcon"
        remixicon="RiExternalLinkLine"
        aria-hidden="true"
      />
    ),
    destructive: false,
  },
  {
    id: "assign",
    label: "Assign Members",
    icon: (
      <IconPlaceholder
        lucide="UserPlusIcon"
        tabler="IconUserPlus"
        hugeicons="UserAdd01Icon"
        phosphor="UserPlusIcon"
        remixicon="RiUserAddLine"
        aria-hidden="true"
      />
    ),
    destructive: false,
  },
  {
    id: "milestone",
    label: "Set Milestone",
    icon: (
      <IconPlaceholder
        lucide="FlagIcon"
        tabler="IconFlag"
        hugeicons="Flag03Icon"
        phosphor="FlagIcon"
        remixicon="RiFlagLine"
        aria-hidden="true"
      />
    ),
    destructive: false,
  },
  {
    id: "duplicate",
    label: "Duplicate",
    icon: (
      <IconPlaceholder
        lucide="CopyIcon"
        tabler="IconCopy"
        hugeicons="Copy01Icon"
        phosphor="CopyIcon"
        remixicon="RiFileCopyLine"
        aria-hidden="true"
      />
    ),
    destructive: false,
  },
  {
    id: "archive",
    label: "Archive",
    icon: (
      <IconPlaceholder
        lucide="ArchiveIcon"
        tabler="IconArchive"
        hugeicons="Archive01Icon"
        phosphor="ArchiveIcon"
        remixicon="RiArchiveLine"
        aria-hidden="true"
      />
    ),
    destructive: true,
  },
]

// ── Notification Types ──

export type NotificationType =
  | "mention"
  | "comment"
  | "share"
  | "invite"
  | "billing"
  | "security"
  | "feature"
  | "deployment"
  | "usage"
  | "system"
  | "task"
  | "approval"
  | "integration"
  | "achievement"
  | "feedback"
  | "team_join"
  | "reaction"
  | "review"
  | "event"

export type NotificationVariant = "info" | "success" | "warning" | "destructive"

export type NotificationAction = {
  label: string
  variant?: "default" | "outline" | "destructive"
}

export type NotificationAttachment = {
  name: string
  size: string
}

export type NotificationAvatar = {
  src: string
  fallback: string
}

export type NotificationGroupMember = {
  src: string
  fallback: string
  online?: boolean
}

export type NotificationMeta = {
  label: string
  value: string
  color?: string
}

export type Notification = {
  id: string
  type: NotificationType
  variant?: NotificationVariant
  title: string
  body?: string
  time: string
  unread?: boolean
  avatar?: NotificationAvatar
  username?: string
  link?: string
  badge?: string
  actions?: NotificationAction[]
  attachment?: NotificationAttachment
  meta?: NotificationMeta
  progress?: number
  progressVariant?: "default" | "success"
  avatarGroup?: NotificationGroupMember[]
  avatarGroupCount?: number
  rating?: number
  eventDate?: string
  eventTime?: string
}

// ── Notifications Data ──

export const NOTIFICATIONS: Notification[] = [
  {
    id: "n1",
    type: "mention",
    title: "mentioned you in",
    body: '"Can you review the changes?"',
    time: "2m ago",
    unread: false,
    avatar: {
      src: "https://images.unsplash.com/photo-1494790108377-be9c29b29330?w=96&h=96&dpr=2&q=80",
      fallback: "SR",
    },
    username: "@sarah_smith",
    link: "#PR-1024",
  },
  {
    id: "n2",
    type: "approval",
    variant: "warning",
    title: "Pending approval",
    body: "Design System v2.0 release requires your approval before deployment.",
    time: "5m ago",
    unread: true,
    actions: [
      { label: "Approve", variant: "default" },
      { label: "Review", variant: "outline" },
    ],
    meta: { label: "Priority", value: "High", color: "text-warning" },
  },
  {
    id: "n3",
    type: "share",
    title: "shared",
    body: "Project Timeline",
    time: "15m ago",
    unread: true,
    avatar: {
      src: "https://images.unsplash.com/photo-1485206412256-701ccc5b93ca?w=96&h=96&dpr=2&q=80",
      fallback: "MA",
    },
    username: "@maverick",
    attachment: {
      name: "project-plan.pdf",
      size: "2mb",
    },
  },
  {
    id: "n4",
    type: "task",
    variant: "info",
    title: "Task assigned to you",
    body: "Implement user authentication flow for the mobile app.",
    time: "30m ago",
    unread: true,
    meta: { label: "Due", value: "Tomorrow", color: "text-destructive" },
  },
  {
    id: "n4b",
    type: "team_join",
    variant: "success",
    title: "4 people joined your workspace",
    body: "Sarah, Mike, Emma and James just joined ReUI Pro.",
    time: "45m ago",
    unread: true,
    avatarGroup: [
      {
        src: "https://images.unsplash.com/photo-1519699047748-de8e457a634e?w=96&h=96&dpr=2&q=80",
        fallback: "SC",
        online: true,
      },
      {
        src: "https://images.unsplash.com/photo-1584308972272-9e4e7685e80f?w=96&h=96&dpr=2&q=80",
        fallback: "MR",
      },
      {
        src: "https://images.unsplash.com/photo-1485893086445-ed75865251e0?w=96&h=96&dpr=2&q=80",
        fallback: "EW",
      },
    ],
    avatarGroupCount: 1,
  },
  {
    id: "n4c",
    type: "reaction",
    variant: "info",
    title: "Reactions on your comment",
    body: "Sarah and 2 others reacted to your comment in #design-system.",
    time: "1h ago",
    avatarGroup: [
      {
        src: "https://images.unsplash.com/photo-1494790108377-be9c29b29330?w=96&h=96&dpr=2&q=80",
        fallback: "SR",
        online: true,
      },
      {
        src: "https://images.unsplash.com/photo-1485206412256-701ccc5b93ca?w=96&h=96&dpr=2&q=80",
        fallback: "MA",
      },
    ],
    avatarGroupCount: 1,
    badge: "👍 5",
  },
  {
    id: "n4d",
    type: "review",
    variant: "success",
    title: "New review received",
    body: "Emma left a review on Design System v2.0.",
    time: "2h ago",
    avatar: {
      src: "https://images.unsplash.com/photo-1485893086445-ed75865251e0?w=96&h=96&dpr=2&q=80",
      fallback: "EW",
    },
    username: "@emma",
    rating: 4,
  },
  {
    id: "n4e",
    type: "event",
    variant: "info",
    title: "Upcoming event reminder",
    body: "Design system review with the product team.",
    time: "3h ago",
    unread: true,
    eventDate: "Mar 3, 2026",
    eventTime: "10:00 to 11:00 AM",
    meta: { label: "Where", value: "Google Meet", color: "text-info" },
    actions: [
      { label: "Join", variant: "default" },
      { label: "Decline", variant: "outline" },
    ],
  },
  {
    id: "n5",
    type: "invite",
    variant: "info",
    title: "Team Invitation",
    body: "Alex invited you to join ReUI Pro.",
    time: "1h ago",
    unread: false,
    actions: [
      { label: "Accept", variant: "default" },
      { label: "Decline", variant: "outline" },
    ],
  },
  {
    id: "n6",
    type: "integration",
    variant: "success",
    title: "Slack connected",
    body: "Your Slack workspace is now synced with notifications.",
    time: "2h ago",
  },
  {
    id: "n7",
    type: "billing",
    variant: "info",
    title: "Payment processed",
    body: "Your monthly subscription was renewed.",
    time: "3h ago",
    badge: "$49.00",
  },
  {
    id: "n8",
    type: "achievement",
    variant: "success",
    title: "Monthly milestone reached!",
    body: "100 of 100 tasks completed this month. Outstanding work!",
    time: "4h ago",
    progress: 100,
    progressVariant: "success",
    meta: { label: "Goal", value: "100 tasks", color: "text-success" },
  },
  {
    id: "n9",
    type: "security",
    variant: "destructive",
    title: "New sign-in detected",
    body: "We noticed a new login from Mac OS, Chrome.",
    time: "Yesterday",
  },
  {
    id: "n10",
    type: "feedback",
    variant: "info",
    title: "Feedback requested",
    body: "How was your experience with the new dashboard?",
    time: "Yesterday",
    actions: [
      { label: "Rate", variant: "default" },
      { label: "Later", variant: "outline" },
    ],
  },
  {
    id: "n11",
    type: "feature",
    variant: "warning",
    title: "Introducing AI Copilot",
    body: "Generate code, fix bugs, and write tests faster with our new AI assistant.",
    time: "2 days ago",
  },
  {
    id: "n12",
    type: "comment",
    variant: "info",
    title: "New comment on Issue #84",
    body: '"I think we should prioritize this for the next sprint..."',
    time: "3 days ago",
  },
  {
    id: "n13",
    type: "deployment",
    variant: "success",
    title: "Deployment successful",
    body: "Production branch deployed to Vercel.",
    time: "4 days ago",
    meta: { label: "Env", value: "Production", color: "text-success" },
  },
  {
    id: "n14",
    type: "usage",
    variant: "warning",
    title: "API usage at 80%",
    body: "You've used 80% of your monthly API quota.",
    time: "5 days ago",
    progress: 80,
  },
  {
    id: "n15",
    type: "system",
    variant: "info",
    title: "Scheduled maintenance",
    body: "We'll be performing maintenance on Feb 28, 2026 at 2:00 AM UTC.",
    time: "1 week ago",
  },
]
