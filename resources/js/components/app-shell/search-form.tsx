"use client"

import { useEffect, useId, useState } from "react"
import { Link, usePage } from '@inertiajs/react'

import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Kbd } from "@/components/ui/kbd"
import {
  SidebarGroup,
  SidebarGroupContent,
} from "@/components/ui/sidebar"
import { IconPlaceholder } from "@/components/icon-placeholder"
import { useHospital } from '../hospital'
import { visibleNavigation } from './data'

const searchAliases: Record<string, string> = {
  'plastic-surgeries': 'plastic surgery',
  'medical-directory': 'daftar medis',
  'pharmacy-summary': 'farmasi transaksi obat scan ktp ocr',
  'pharmacy-billing-audit': 'tagihan farmasi',
  'pharmacy-packages': 'paket obat harga',
  'document-library': 'perpustakaan dokumen',
  'roxy-chat': 'asisten kecerdasan buatan tanya',
  'leave-requests': 'cuti pengunduran diri',
  'leave-history': 'riwayat cuti',
  'attendance-report': 'absensi jam kerja',
  salaries: 'gaji mingguan penggajian',
  medical: 'medis',
  'medical-records': 'rekap rekam medis',
}

export function SearchForm() {
  const [open, setOpen] = useState(false)
  const [cursor, setCursor] = useState(0)
  const [query, setQuery] = useState('')
  const { navigation_access: access } = usePage<{ navigation_access?: { hidden: string[] } }>().props
  const searchInputId = useId()
  const entries = visibleNavigation(access?.hidden, useHospital()).flatMap(item => item.children
    ? item.children.filter(child => child.href).map(child => ({ ...child, parent: item.label }))
    : item.href ? [{ ...item, parent: '' }] : [])
  const keyword = query.trim().toLocaleLowerCase()
  const results = entries.filter(entry => `${entry.parent} ${entry.label} ${searchAliases[entry.id] ?? ''}`.toLocaleLowerCase().includes(keyword))

  const currentIndex = Math.min(cursor, Math.max(0, results.length - 1))
  useEffect(() => {
    if (open) document.getElementById(searchInputId + '-' + currentIndex)?.scrollIntoView({ block: 'nearest' })
  }, [open, currentIndex, searchInputId, query])

  function changeOpen(value: boolean) {
    setCursor(0)
    setOpen(value)
    if (!value) setQuery('')
  }

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key.toLowerCase() === "k" && (event.metaKey || event.ctrlKey)) {
        event.preventDefault()
        setOpen(true)
      }
    }

    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [])

  return (
    <>
      {/* Sidebar */}
      <SidebarGroup className="py-0">
        <SidebarGroupContent className="relative">
          <Button
            id="search"
            type="button"
            variant="outline"
            className="hover:bg-background h-8 w-full justify-start pl-7 font-normal transition-[width] duration-200 ease-linear in-data-[state=collapsed]:w-8! in-data-[state=collapsed]:pl-4! in-data-[state=collapsed]:text-transparent"
            onClick={() => setOpen(true)}
          >
            Cari menu...
          </Button>
          <IconPlaceholder
            lucide="SearchIcon"
            tabler="IconSearch"
            hugeicons="Search01Icon"
            phosphor="MagnifyingGlassIcon"
            remixicon="RiSearchLine"
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 opacity-50 select-none"
          />
          <Kbd className="absolute top-1/2 right-2 -translate-y-1/2 in-data-[state=collapsed]:hidden">
            ⌘K
          </Kbd>
        </SidebarGroupContent>
      </SidebarGroup>

      <Dialog open={open} onOpenChange={changeOpen}>
        <DialogContent className="max-h-[80dvh] max-w-md gap-3 overflow-y-auto px-4 py-4">
          <DialogHeader className="sr-only">
            <DialogTitle>Cari menu</DialogTitle>
            <DialogDescription>Cari menu yang tersedia untuk akun Anda.</DialogDescription>
          </DialogHeader>
          <div className="relative flex items-center gap-3">
            <IconPlaceholder
              lucide="SearchIcon"
              tabler="IconSearch"
              hugeicons="Search01Icon"
              phosphor="MagnifyingGlassIcon"
              remixicon="RiSearchLine"
              aria-hidden="true"
              className="pointer-events-none size-4 opacity-60 select-none"
            />
            <Input
              id={searchInputId}
              className="h-10 border-none p-0 shadow-none outline-none focus-visible:ring-0"
              autoFocus
              placeholder="Cari menu..."
              aria-label="Cari menu"
              value={query}
              role="combobox"
              aria-expanded={open}
              aria-controls={searchInputId + '-results'}
              aria-activedescendant={results.length ? searchInputId + '-' + currentIndex : undefined}
              onChange={event => { setQuery(event.target.value); setCursor(0) }}
              onKeyDown={event => {
                if (!results.length || event.nativeEvent.isComposing) return
                if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                  event.preventDefault()
                  setCursor((currentIndex + (event.key === 'ArrowDown' ? 1 : -1) + results.length) % results.length)
                } else if (event.key === 'Enter') {
                  event.preventDefault()
                  document.getElementById(searchInputId + '-' + currentIndex)?.click()
                }
              }}
            />
          </div>
          <nav id={searchInputId + '-results'} role="listbox" aria-label="Hasil pencarian" className="border-border grid gap-1 border-t pt-2">
            {results.length ? results.map((entry, index) => <Link key={entry.id} id={searchInputId + '-' + index}
              role="option" aria-selected={index === currentIndex} href={entry.href!}
              onClick={() => changeOpen(false)}
              className="hover:bg-accent aria-selected:bg-accent focus-visible:bg-accent rounded-xl px-3 py-2 outline-none">
              <span className="block font-medium">{entry.label}</span>
              {entry.parent && <span className="text-muted-foreground text-xs">{entry.parent}</span>}
            </Link>) : <p role="status" className="text-muted-foreground px-3 py-2">Menu tidak ditemukan.</p>}
          </nav>
        </DialogContent>
      </Dialog>
    </>
  )
}
