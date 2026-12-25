'use client';

import { useEffect, useState, type ReactNode } from 'react';
import { router, usePage } from '@inertiajs/react';
import { Badge } from '@/components/reui/badge';
import { Rating } from '@/components/reui/rating';
import { cn } from 'cn';

import { Avatar, AvatarFallback, AvatarGroup, AvatarGroupCount, AvatarImage } from '@/components/ui/avatar';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import { ButtonGroup } from '@/components/ui/button-group';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Progress } from '@/components/ui/progress';
import { ScrollArea } from '@/components/ui/scroll-area';
import { Separator } from '@/components/ui/separator';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { IconPlaceholder } from '@/components/icon-placeholder';
import { PushNotificationSettings } from './push-notifications';

import {
    NOTIFICATIONS,
    type Notification,
    type NotificationGroupMember,
    type NotificationType,
    type NotificationVariant,
} from './data';

const NOTIFICATION_ICONS: Record<NotificationType, ReactNode> = {
    mention: (
        <IconPlaceholder
            lucide="MessageSquareIcon"
            tabler="IconMessageDots"
            hugeicons="Message02Icon"
            phosphor="ChatIcon"
            remixicon="RiChat4Line"
            aria-hidden="true"
        />
    ),
    comment: (
        <IconPlaceholder
            lucide="MessageSquareIcon"
            tabler="IconMessageDots"
            hugeicons="Message02Icon"
            phosphor="ChatIcon"
            remixicon="RiChat4Line"
            aria-hidden="true"
        />
    ),
    share: (
        <IconPlaceholder
            lucide="PaperclipIcon"
            tabler="IconPaperclip"
            hugeicons="Attachment02Icon"
            phosphor="PaperclipIcon"
            remixicon="RiAttachment2"
            aria-hidden="true"
        />
    ),
    invite: (
        <IconPlaceholder
            lucide="UserPlusIcon"
            tabler="IconUserPlus"
            hugeicons="UserAdd01Icon"
            phosphor="UserPlusIcon"
            remixicon="RiUserAddLine"
            aria-hidden="true"
        />
    ),
    billing: (
        <IconPlaceholder
            lucide="CreditCardIcon"
            tabler="IconCreditCard"
            hugeicons="CreditCardIcon"
            phosphor="CreditCardIcon"
            remixicon="RiBankCardLine"
            aria-hidden="true"
        />
    ),
    security: (
        <IconPlaceholder
            lucide="ShieldAlertIcon"
            tabler="IconShieldExclamation"
            hugeicons="ShieldEnergyIcon"
            phosphor="ShieldWarningIcon"
            remixicon="RiShieldLine"
            aria-hidden="true"
        />
    ),
    feature: (
        <IconPlaceholder
            lucide="SparklesIcon"
            tabler="IconSparkles"
            hugeicons="SparklesIcon"
            phosphor="SparkleIcon"
            remixicon="RiSparklingLine"
            aria-hidden="true"
        />
    ),
    deployment: (
        <IconPlaceholder
            lucide="RocketIcon"
            tabler="IconRocket"
            hugeicons="RocketIcon"
            phosphor="RocketIcon"
            remixicon="RiRocketLine"
            aria-hidden="true"
        />
    ),
    usage: (
        <IconPlaceholder
            lucide="ActivityIcon"
            tabler="IconActivity"
            hugeicons="Pulse01Icon"
            phosphor="ActivityIcon"
            remixicon="RiPulseLine"
            aria-hidden="true"
        />
    ),
    system: (
        <IconPlaceholder
            lucide="AlertCircleIcon"
            tabler="IconAlertCircle"
            hugeicons="AlertCircleIcon"
            phosphor="WarningCircleIcon"
            remixicon="RiErrorWarningLine"
            aria-hidden="true"
        />
    ),
    task: (
        <IconPlaceholder
            lucide="CircleCheckIcon"
            tabler="IconCircleCheck"
            hugeicons="CheckmarkCircle02Icon"
            phosphor="CheckCircleIcon"
            remixicon="RiCheckboxCircleLine"
            aria-hidden="true"
        />
    ),
    approval: (
        <IconPlaceholder
            lucide="CircleCheckIcon"
            tabler="IconCircleCheck"
            hugeicons="CheckmarkCircle02Icon"
            phosphor="CheckCircleIcon"
            remixicon="RiCheckboxCircleLine"
            aria-hidden="true"
        />
    ),
    integration: (
        <IconPlaceholder
            lucide="LinkIcon"
            tabler="IconLink"
            hugeicons="Link01Icon"
            phosphor="LinkIcon"
            remixicon="RiLinkM"
            aria-hidden="true"
        />
    ),
    achievement: (
        <IconPlaceholder
            lucide="StarIcon"
            tabler="IconStar"
            hugeicons="StarIcon"
            phosphor="StarIcon"
            remixicon="RiStarLine"
            aria-hidden="true"
        />
    ),
    feedback: (
        <IconPlaceholder
            lucide="ThumbsUpIcon"
            tabler="IconThumbUp"
            hugeicons="ThumbsUpIcon"
            phosphor="ThumbsUpIcon"
            remixicon="RiThumbUpLine"
            aria-hidden="true"
        />
    ),
    team_join: (
        <IconPlaceholder
            lucide="UsersIcon"
            tabler="IconUsers"
            hugeicons="UserMultiple02Icon"
            phosphor="UsersIcon"
            remixicon="RiGroupLine"
            aria-hidden="true"
        />
    ),
    reaction: (
        <IconPlaceholder
            lucide="SmileIcon"
            tabler="IconMoodSmile"
            hugeicons="SmileIcon"
            phosphor="SmileyIcon"
            remixicon="RiEmotionHappyLine"
            aria-hidden="true"
        />
    ),
    review: (
        <IconPlaceholder
            lucide="StarIcon"
            tabler="IconStar"
            hugeicons="StarIcon"
            phosphor="StarIcon"
            remixicon="RiStarLine"
            aria-hidden="true"
        />
    ),
    event: (
        <IconPlaceholder
            lucide="CalendarIcon"
            tabler="IconCalendarEvent"
            hugeicons="Calendar04Icon"
            phosphor="CalendarBlankIcon"
            remixicon="RiCalendarLine"
            aria-hidden="true"
        />
    ),
};

const VARIANT_COLORS: Record<NotificationVariant, string> = {
    info: 'text-info',
    success: 'text-success',
    warning: 'text-warning',
    destructive: 'text-destructive',
};

// ── Notification Avatar Group ──

function NotifAvatarGroup({ members, count }: { members: NotificationGroupMember[]; count?: number }) {
    return (
        <AvatarGroup className="mt-1.5 -space-x-1">
            {members.map((m) => (
                <Avatar key={m.src} className="size-5">
                    <AvatarImage src={m.src} alt={m.fallback} />
                    <AvatarFallback className="text-[9px]">{m.fallback}</AvatarFallback>
                </Avatar>
            ))}
            {count && count > 0 ? (
                <AvatarGroupCount className="size-5 text-[9px] leading-none">+{count}</AvatarGroupCount>
            ) : null}
        </AvatarGroup>
    );
}

// ── Segmented Meta Badge ──

function MetaBadge({ label, value, color }: { label: string; value: string; color?: string }) {
    return (
        <span className="border-border/60 inline-flex h-[18px] shrink-0 items-center overflow-hidden rounded-sm border text-[10px] font-medium">
            <span className="bg-muted/60 text-muted-foreground border-border/50 flex h-full items-center border-r px-1.5 leading-none">
                {label}
            </span>
            <span className={cn('flex h-full items-center px-1.5 leading-none', color || 'text-foreground')}>
                {value}
            </span>
        </span>
    );
}

// ── Mini Progress Bar ──

function MiniProgress({ value, variant = 'default' }: { value: number; variant?: 'default' | 'success' }) {
    const indicatorColor =
        variant === 'success'
            ? '**:data-[slot=progress-indicator]:bg-success'
            : value >= 80
              ? '**:data-[slot=progress-indicator]:bg-warning'
              : '**:data-[slot=progress-indicator]:bg-primary';

    return (
        <div className="bg-muted/55 relative mt-1.5 h-1 overflow-hidden rounded-full">
            <div
                className="text-muted-foreground pointer-events-none absolute inset-0 opacity-20"
                aria-hidden="true"
                style={{
                    backgroundImage:
                        'repeating-linear-gradient(-45deg, currentColor 0, currentColor 1px, transparent 0, transparent 4px)',
                }}
            />
            <Progress
                value={value}
                className={cn(
                    'absolute inset-0 gap-0',
                    '**:data-[slot=progress-track]:h-full **:data-[slot=progress-track]:rounded-none **:data-[slot=progress-track]:bg-transparent',
                    '**:data-[slot=progress-indicator]:rounded-none',
                    indicatorColor,
                )}
            />
        </div>
    );
}

// ── Notification Item ──

function NotificationItem({ notification }: { notification: Notification }) {
    const {
        type,
        variant = 'info',
        title,
        body,
        time,
        unread,
        avatar,
        username,
        link,
        badge,
        actions,
        attachment,
        meta,
        progress,
        avatarGroup,
        avatarGroupCount,
        rating,
        eventDate,
        eventTime,
        progressVariant,
    } = notification;

    const iconColor = VARIANT_COLORS[variant];
    const hasAvatar = Boolean(avatar);
    const hasActions = Boolean(actions?.length);
    const hasInteractiveChildren = hasActions || Boolean(attachment);

    const content = (
        <>
            {/* Left column: Avatar or Icon */}
            <div className="shrink-0">
                {hasAvatar ? (
                    <Avatar size="sm">
                        <AvatarImage src={avatar?.src} alt={avatar?.fallback} />
                        <AvatarFallback>{avatar?.fallback}</AvatarFallback>
                    </Avatar>
                ) : (
                    <div className={cn('flex size-6 items-center justify-center [&_svg]:size-4', iconColor)}>
                        {NOTIFICATION_ICONS[type]}
                    </div>
                )}
            </div>

            {/* Content */}
            <div className="min-w-0 flex-1 space-y-1">
                {/* Title row */}
                <div className="flex items-start justify-between gap-2">
                    <p className="text-foreground text-xs leading-snug">
                        {username && <span className="text-primary font-medium">{username}</span>}{' '}
                        {hasAvatar ? (
                            <>
                                {title} {link && <span className="text-primary font-medium">{link}</span>}
                            </>
                        ) : (
                            <span className="font-medium">{title}</span>
                        )}
                    </p>
                    {badge && (
                        <Badge variant="outline" size="sm">
                            {badge}
                        </Badge>
                    )}
                </div>

                {/* Body */}
                {body && <p className="text-muted-foreground line-clamp-2 text-xs">{body}</p>}

                {/* Avatar group */}
                {avatarGroup && avatarGroup.length > 0 && (
                    <NotifAvatarGroup members={avatarGroup} count={avatarGroupCount} />
                )}

                {/* Star rating */}
                {rating !== undefined && <Rating rating={rating} size="sm" className="mt-0.5" />}

                {/* Event date/time chip */}
                {(eventDate || eventTime) && (
                    <div className="bg-muted/50 border-border/50 text-muted-foreground mt-1 inline-flex items-center gap-1.5 rounded-sm border px-2 py-1 text-[11px]">
                        <IconPlaceholder
                            lucide="CalendarIcon"
                            tabler="IconCalendarEvent"
                            hugeicons="Calendar04Icon"
                            phosphor="CalendarBlankIcon"
                            remixicon="RiCalendarLine"
                            aria-hidden="true"
                            className="size-3 shrink-0 opacity-60"
                        />
                        {eventDate && <span className="text-foreground font-medium">{eventDate}</span>}
                        {eventTime && <span className="opacity-70">{eventTime}</span>}
                    </div>
                )}

                {/* Progress bar */}
                {progress !== undefined && <MiniProgress value={progress} variant={progressVariant} />}

                {/* Attachment */}
                {attachment && (
                    <div className="flex items-center gap-1 py-1">
                        <ButtonGroup>
                            <Button variant="outline" size="xs">
                                <IconPlaceholder
                                    lucide="PaperclipIcon"
                                    tabler="IconPaperclip"
                                    hugeicons="Attachment02Icon"
                                    phosphor="PaperclipIcon"
                                    remixicon="RiAttachment2"
                                    aria-hidden="true"
                                />
                                {attachment.name}
                                <span className="opacity-60">({attachment.size})</span>
                            </Button>
                            <Button variant="outline" size="icon-xs" aria-label="Download">
                                <IconPlaceholder
                                    lucide="DownloadIcon"
                                    tabler="IconDownload"
                                    hugeicons="Download01Icon"
                                    phosphor="DownloadSimpleIcon"
                                    remixicon="RiDownload2Line"
                                    aria-hidden="true"
                                />
                            </Button>
                        </ButtonGroup>
                    </div>
                )}

                {/* Actions */}
                {hasActions && (
                    <div className="flex items-center gap-1 py-1">
                        {actions?.map((action) => (
                            <Button
                                key={action.label}
                                size="xs"
                                variant={action.variant === 'outline' ? 'outline' : 'default'}
                            >
                                {action.label}
                            </Button>
                        ))}
                    </div>
                )}

                {/* Timestamp + Meta badge on the same line */}
                <div className="flex items-center gap-2 pt-0.5">
                    <p className="text-muted-foreground text-[11px]">{time}</p>
                    {meta && <MetaBadge label={meta.label} value={meta.value} color={meta.color} />}
                </div>
            </div>
        </>
    );

    return (
        <div className="relative">
            {/* Unread indicator: top-right dot on the row */}
            {unread && (
                <span
                    className="bg-primary ring-background pointer-events-none absolute top-3 right-3 z-10 size-1.5 rounded-full ring-1"
                    aria-hidden="true"
                />
            )}
            {hasInteractiveChildren ? (
                <div className="flex w-full items-start gap-2 p-2 text-left">{content}</div>
            ) : (
                <Button
                    variant="ghost"
                    className="h-auto w-full items-start justify-start rounded-none p-2 text-left whitespace-normal"
                >
                    {content}
                </Button>
            )}
        </div>
    );
}

// ── Notifications Panel ──

type InboxItem = {
    id: number;
    source_type: 'user_inbox' | 'incoming_letter' | 'meeting_minutes';
    title: string;
    message: string;
    created_at: string;
    unread: boolean;
};

type InboxDetail = {
    fields: [string, string][];
    attachments: { id: number; name: string; url: string | null }[];
};

function NotificationDetails({ item }: { item: InboxItem }) {
    const [detail, setDetail] = useState<InboxDetail | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        const controller = new AbortController();
        fetch(`/notifications/items/${item.source_type}/${item.id}`, {
            credentials: 'same-origin',
            signal: controller.signal,
            headers: { Accept: 'application/json' },
        }).then(response => {
            if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) throw new Error('Detail unavailable');
            return response.json() as Promise<InboxDetail>;
        }).then(setDetail).catch(() => {
            if (!controller.signal.aborted) setFailed(true);
        });
        return () => controller.abort();
    }, [item.id, item.source_type]);

    if (failed) return <p className="text-destructive text-sm">Detail tidak dapat dimuat.</p>;
    if (!detail) return <p className="text-muted-foreground text-sm">Memuat detail...</p>;
    return (
        <div className="max-h-[60dvh] space-y-4 overflow-y-auto">
            <dl className="grid gap-3 sm:grid-cols-2">
                {detail.fields.map(([label, value]) => (
                    <div key={label} className="min-w-0 space-y-1">
                        <dt className="text-muted-foreground text-xs">{label}</dt>
                        <dd className="text-sm whitespace-pre-wrap break-words">{value || '—'}</dd>
                    </div>
                ))}
            </dl>
            <div className="space-y-2">
                <p className="text-sm font-medium">Lampiran</p>
                {detail.attachments.length ? detail.attachments.map(file => file.url ? (
                    <a key={file.id} href={file.url} target="_blank" rel="noopener noreferrer"
                        className="text-primary block text-sm underline break-words">{file.name}</a>
                ) : (
                    <p key={file.id} className="text-muted-foreground text-sm break-words">{file.name} · Berkas belum tersedia</p>
                )) : <p className="text-muted-foreground text-sm">Tidak ada lampiran.</p>}
            </div>
        </div>
    );
}

function NotificationsPanel({ notifications, unreadCount }: { notifications: InboxItem[]; unreadCount: number }) {
    const [selectedNotification, setSelectedNotification] = useState<InboxItem | null>(null);
    const [query, setQuery] = useState('');
    const [unreadOnly, setUnreadOnly] = useState(false);
    const keyword = query.trim().toLowerCase();
    const visible = notifications.filter(item => (!unreadOnly || item.unread) &&
        [item.title, item.message].some(value => value.toLowerCase().includes(keyword)));

    return (
        <>
            {/* Header */}
            <div className="border-border/40 flex items-center justify-between border-b px-4 py-3">
                <div className="flex min-w-0 items-center gap-2">
                    <span className="truncate text-sm font-semibold">Notifications</span>
                    {unreadCount > 0 && (
                        <Badge size="xs" className="rounded-full!">
                            {unreadCount}
                        </Badge>
                    )}
                </div>
                <TooltipProvider>
                    <Tooltip>
                        <TooltipTrigger
                            render={
                                <Button
                                    variant="ghost"
                                    size="icon-xs"
                                    className="opacity-60 hover:opacity-100"
                                    aria-label="Mark all as read"
                                    onClick={() => router.post('/notifications/read-all', {}, { preserveScroll: true })}
                                />
                            }
                        >
                            <IconPlaceholder
                                lucide="CheckCheckIcon"
                                tabler="IconChecks"
                                hugeicons="Tick01Icon"
                                phosphor="ChecksIcon"
                                remixicon="RiCheckDoubleLine"
                                className="size-3.5"
                                aria-hidden="true"
                            />
                        </TooltipTrigger>
                        <TooltipContent>Mark all as read</TooltipContent>
                    </Tooltip>
                </TooltipProvider>
            </div>

            <PushNotificationSettings />
            <div className="flex items-center gap-2 px-3 py-2">
                <Input type="search" className="min-w-0" placeholder="Cari notifikasi…" aria-label="Cari notifikasi" value={query} onChange={e => setQuery(e.target.value)} />
                <Button type="button" size="sm" aria-pressed={unreadOnly} variant={unreadOnly ? 'default' : 'outline'}
                    onClick={() => setUnreadOnly(value => !value)}>Belum dibaca</Button>
            </div>
            {/* Content */}
            <div className="relative flex max-h-full">
                <ScrollArea className="max-h-[320px] grow">
                    {visible.length > 0 ? visible.map((notification, index) => (
                        <div key={`${notification.source_type}:${notification.id}`}>
                            <Button variant="ghost"
                                type="button"
                                onClick={() => {
                                    setSelectedNotification(notification);
                                    if (notification.unread) router.post(`/notifications/items/${notification.source_type}/${notification.id}/read`, {}, { preserveScroll: true });
                                }}
                                className="h-auto min-w-0 justify-start whitespace-normal p-0 hover:bg-muted/50 flex w-full flex-col items-start gap-1 px-3 py-3 text-left"
                            >
                                <span className="flex w-full items-center justify-between gap-2 text-sm font-semibold">
                                    <span>{notification.title}</span>
                                    {notification.unread && <span className="bg-primary size-2 shrink-0 rounded-full" aria-label="Unread" />}
                                </span>
                                <span className="text-muted-foreground line-clamp-3 text-xs">{notification.message}</span>
                                <span className="text-muted-foreground text-[11px]">{notification.created_at}</span>
                            </Button>
                            {index < visible.length - 1 && <Separator className="opacity-60" />}
                        </div>
                    )) : <p className="text-muted-foreground px-4 py-8 text-center text-sm">{notifications.length ? 'Tidak ada notifikasi yang cocok.' : 'Belum ada notifikasi.'}</p>}
                </ScrollArea>
            </div>

            {/* Footer */}
            <div className="border-border/60 border-t px-2 py-1">
                <Button variant="ghost" size="sm" className="w-full text-xs" disabled={!notifications.length} onClick={() => {
                    if (window.confirm('Hapus semua notifikasi, termasuk yang tidak terlihat dalam filter?')) router.post('/notifications/delete-all', {}, { preserveScroll: true });
                }}>
                    Clear notifications
                </Button>
            </div>
            <Dialog open={selectedNotification !== null} onOpenChange={(open) => !open && setSelectedNotification(null)}>
                <DialogContent className="max-h-[90dvh] sm:max-w-2xl">
                    <DialogHeader>
                        <DialogTitle>{selectedNotification?.title}</DialogTitle>
                        <DialogDescription>{selectedNotification?.created_at}</DialogDescription>
                    </DialogHeader>
                    {selectedNotification && <NotificationDetails key={`${selectedNotification.source_type}:${selectedNotification.id}`} item={selectedNotification} />}
                    <DialogFooter>
                        <Button variant="destructive" onClick={() => {
                            if (selectedNotification) router.post(`/notifications/items/${selectedNotification.source_type}/${selectedNotification.id}/delete`, {}, { preserveScroll: true });
                            setSelectedNotification(null);
                        }}>Delete</Button>
                        <Button variant="outline" onClick={() => setSelectedNotification(null)}>Close</Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    );
}

// ── Notifications Popover ──

export function NotificationsPopover() {
    const props = usePage<{ notifications?: InboxItem[]; notification_unread?: number }>().props;
    const [inbox, setInbox] = useState({ items: props.notifications ?? [], unread: props.notification_unread ?? 0 });

    useEffect(() => {
        setInbox({ items: props.notifications ?? [], unread: props.notification_unread ?? 0 });
    }, [props.notifications, props.notification_unread]);

    useEffect(() => {
        let controller: AbortController | undefined;
        async function refresh() {
            if (document.hidden || controller) return;
            controller = new AbortController();
            try {
                const response = await fetch('/notifications', {
                    credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
                    headers: { Accept: 'application/json' },
                });
                if (response.ok && response.headers.get('content-type')?.includes('application/json')) {
                    const data: { items: InboxItem[]; unread: number } = await response.json();
                    setInbox(data);
                }
            } catch {
                // The next poll retries after a connection failure.
            } finally {
                controller = undefined;
            }
        }
        const timer = window.setInterval(refresh, 15000);
        document.addEventListener('visibilitychange', refresh);
        return () => {
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', refresh);
            controller?.abort();
        };
    }, []);

    const hasUnread = inbox.unread > 0;

    return (
        <Popover>
            <PopoverTrigger
                aria-label="Open notifications"
                render={
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label="Notifications"
                        className="relative [&_svg]:opacity-60 [&_svg]:hover:opacity-100"
                    />
                }
            >
                <IconPlaceholder
                    lucide="BellIcon"
                    tabler="IconBell"
                    hugeicons="NotificationIcon"
                    phosphor="BellIcon"
                    remixicon="RiNotificationLine"
                    aria-hidden="true"
                />
                {hasUnread && (
                    <span className="bg-primary absolute top-0.5 right-1 size-1.5 rounded-full" aria-hidden="true" />
                )}
            </PopoverTrigger>

            <PopoverContent side="bottom" align="end" sideOffset={8} className="max-h-[85dvh] w-80 max-w-[calc(100vw-1.5rem)] gap-0 overflow-y-auto p-0">
                <NotificationsPanel notifications={inbox.items} unreadCount={inbox.unread} />
            </PopoverContent>
        </Popover>
    );
}
