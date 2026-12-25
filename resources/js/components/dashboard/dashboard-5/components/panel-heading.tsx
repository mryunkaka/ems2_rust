import { Activity, Banknote, ChartNoAxesCombined, ClipboardList, Clock, FileHeart, Pill, Trophy, UsersRound } from 'lucide-react';
import { Item, ItemMedia } from '@/components/ui/item';

const panelIcons: Record<string, typeof Activity> = {
    'Rekam Medis per Jenis Operasi': FileHeart,
    'Aktivitas Rekam Medis': ChartNoAxesCombined,
    'Tenaga Medis per Unit': UsersRound,
    'Perlu Perhatian': ClipboardList,
    'Rekap Farmasi': Pill,
    'Ranking Duty Farmasi': Clock,
    'Ranking Gaji': Banknote,
    'Penjualan Mingguan (Perusahaan)': ChartNoAxesCombined,
    'Juara Mingguan (Medis)': Trophy,
};

export function PanelCorners() {
  return (
    <>
      <span
        aria-hidden="true"
        className="border-foreground/65 absolute top-0 left-0 size-2 border-t border-l"
      />
      <span
        aria-hidden="true"
        className="border-foreground/65 absolute right-0 bottom-0 size-2 border-r border-b"
      />
    </>
  )
}

export function PanelHeading({
  title,
  description,
}: {
  title: string
  description: string
}) {
  const Icon = panelIcons[title] ?? Activity;
  return (
    <div className="flex items-center gap-3">
      <Item className="bg-primary/10 text-primary size-9 shrink-0 justify-center rounded-xl border-0 p-0">
        <ItemMedia variant="icon"><Icon className="size-4" aria-hidden="true" /></ItemMedia>
      </Item>
      <div className="space-y-0.5">
      <h2 className="text-sm leading-4 font-semibold">{title}</h2>
      <p className="text-muted-foreground text-xs leading-4">{description}</p>
      </div>
    </div>
  )
}