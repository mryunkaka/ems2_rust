import { FormSelect } from "@/components/form-select";
import { nativeSelectClass } from "@/components/ui/select";
import { Head, router, usePage } from "@inertiajs/react";
import { useRef, useState, type FormEvent } from "react";

import { AppShell } from "@/components/app-shell/app-shell";
import { Button } from "@/components/ui/button";
import {
  IdCard,
  Files,
  CalendarDays,
  TrendingUp,
  FilePlus2,
  KeyRound,
  FolderOpen,
  Save,
  Plus,
  CircleAlert,
  CheckCircle2,
} from "lucide-react";
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

const documents: Record<string, string> = {
  file_ktp: "KTP",
  file_skb: "SKB",
  file_sim: "SIM",
  file_kta: "KTA",
  file_kontrak_kerja: "Kontrak Kerja",
  sertifikat_heli: "Sertifikat Heli",
  sertifikat_operasi: "Sertifikat Operasi",
  sertifikat_pelatihan: "Sertifikat Pelatihan",
  file_visum: "Visum",
  sertifikat_operasi_plastik: "Operasi Plastik",
  sertifikat_operasi_kecil: "Operasi Minor",
  sertifikat_operasi_besar: "Operasi Mayor",
  sertifikat_class_co_asst: "Class Co. Assistant",
  sertifikat_class_paramedic: "Class Paramedic",
};
const dateFields: Record<string, string> = {
  tanggal_dikeluarkan_sertifikat_heli: "Tanggal Dikeluarkan Sertifikat Heli",
  sertifikat_heli_valid_from: "Heli Berlaku Mulai",
  sertifikat_heli_valid_until: "Heli Berlaku Sampai",
  tanggal_dikeluarkan_sertifikat_operasi: "Tanggal Sertifikat Operasi",
  tanggal_dikeluarkan_sertifikat_operasi_plastik: "Tanggal Sertifikat Operasi Plastik",
  tanggal_dikeluarkan_sertifikat_operasi_kecil: "Tanggal Sertifikat Operasi Minor",
  tanggal_dikeluarkan_sertifikat_operasi_besar: "Tanggal Sertifikat Operasi Mayor",
  tanggal_dikeluarkan_sertifikat_class_co_asst: "Tanggal Class Co. Assistant",
  tanggal_dikeluarkan_sertifikat_class_paramedic: "Tanggal Class Paramedic",
};
const promotionLabels: Record<string, string> = {
  tanggal_naik_paramedic: "Tanggal Naik Paramedic",
  tanggal_naik_co_asst: "Tanggal Naik Co. Assistant",
  tanggal_naik_dokter: "Tanggal Naik Dokter",
  tanggal_naik_dokter_spesialis: "Tanggal Naik Dokter Spesialis",
  tanggal_join_manager: "Tanggal Join Manager",
};
type Profile = {
  full_name: string;
  position: string | null;
  specialist: boolean;
  specialist_degrees: string | null;
  batch: number | null;
  medical_code: string | null;
  joined: string | null;
  citizen_id: string | null;
  phone: string | null;
  gender: string | null;
  birth: string | null;
  documents: string[];
  available_documents: string[];
  academy_documents: { id: string; name: string; available: boolean }[];
  required_documents: string[];
  dates: Record<string, string | null>;
  promotion_dates: Record<string, string | null>;
};

const sections = {
  identitas: [IdCard, "Identitas medis", "Periksa data pribadi dan identitas Anda di rumah sakit."],
  dokumen: [Files, "Dokumen pendukung", "Gunakan gambar JPG atau PNG hingga 4 MB per dokumen."],
  sertifikat: [
    CalendarDays,
    "Tanggal sertifikat",
    "Isi tanggal penerbitan saat mengunggah sertifikat baru.",
  ],
  jabatan: [
    TrendingUp,
    "Riwayat kenaikan jabatan",
    "Lengkapi tanggal kenaikan sesuai jabatan aktif.",
  ],
  tambahan: [
    FilePlus2,
    "Dokumen tambahan",
    "Sertakan hingga 10 gambar JPG atau PNG, maksimal 4 MB per gambar.",
  ],
  keamanan: [KeyRound, "Keamanan akun", "Kosongkan ketiga kolom jika tidak ingin mengganti PIN."],
  arsip: [
    FolderOpen,
    "Arsip dokumen",
    "Simpan perubahan setiap dokumen secara terpisah dari profil.",
  ],
} as const;

function SectionHeading({ section }: { section: keyof typeof sections }) {
  const [Icon, title, description] = sections[section];
  return (
    <CardHeader className="flex items-start gap-3 border-b px-4 py-4 sm:px-5">
      <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-primary/10 text-primary">
        <Icon aria-hidden className="size-5" />
      </span>
      <div className="space-y-1">
        <CardTitle>
          <h2>{title}</h2>
        </CardTitle>
        <CardDescription>{description}</CardDescription>
      </div>
    </CardHeader>
  );
}

export default function AccountSettings({
  profile,
  suggestions = [],
}: {
  profile: Profile;
  suggestions?: string[];
}) {
  const [extras, setExtras] = useState<number[]>([]);
  const nextExtra = useRef(0);
  const { status, current_account } = usePage<{ status?: string | null; current_account: {photo_url?: string | null} }>().props;
  const [photoBusy, setPhotoBusy] = useState(false);
  const [photoError, setPhotoError] = useState("");
  const photoUrl = current_account?.photo_url || "/default-avatar.svg";
  const [files, setFiles] = useState<Record<string, File>>({});
  const [removed, setRemoved] = useState<string[]>([]);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [upload, setUpload] = useState<number | null>(null);
  const [dates, setDates] = useState(profile.dates);
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const element = event.currentTarget;
    const form = new FormData(element);
    const pin = String(form.get("new_pin") ?? "");
    if (pin || form.get("old_pin") || form.get("confirm_pin")) {
      if (!form.get("old_pin") || !pin || pin !== form.get("confirm_pin")) {
        setErrors({ pin: "Isi PIN lama dan pastikan konfirmasi sama dengan PIN baru." });
        return;
      }
    }
    if (pin && pin === form.get("old_pin")) {
      setErrors({ pin: "PIN baru harus berbeda dari PIN lama." });
      element.querySelector<HTMLInputElement>("#new_pin")?.focus();
      return;
    }
    const invalidFile = [...Object.values(files), ...form.getAll("academy_files[]")].find(
      (file) =>
        file instanceof File &&
        (file.size > 4194304 || !["image/jpeg", "image/png"].includes(file.type)),
    );
    if (invalidFile instanceof File) {
      setErrors({ file: invalidFile.name + " harus berupa JPG atau PNG maksimal 4 MB." });
      return;
    }
    ["old_pin", "new_pin", "confirm_pin"].forEach((key) => {
      if (!form.get(key)) form.delete(key);
    });
    Object.entries(files).forEach(([name, file]) => {
      form.append("document_names[]", name);
      form.append("document_files[]", file);
    });
    [...Object.keys(dateFields), ...Object.keys(profile.promotion_dates)].forEach((name) => {
      const value = form.get(name);
      form.delete(name);
      if (typeof value !== "string" || (!value && !profile.dates[name])) return;
      form.append("date_names[]", name);
      form.append("date_values[]", value);
    });
    removed.forEach((name) => form.append("remove_documents[]", name));
    setBusy(true);
    router.post("/dashboard/account-settings", form, {
      forceFormData: true,
      preserveScroll: true,
      onProgress: (progress) => {
        if (Object.keys(files).length || extras.length) setUpload(progress?.percentage ?? null);
      },
      onError: (e) => setErrors(e as Record<string, string>),
      onSuccess: (page) => {
        setDates((page.props.profile as Profile).dates);
        setErrors({});
        setExtras([]);
        setFiles({});
        setRemoved([]);
        element
          .querySelectorAll<HTMLInputElement>('input[type="password"], input[type="file"]')
          .forEach((input) => {
            input.value = "";
          });
      },
      onFinish: () => {
        setBusy(false);
        setUpload(null);
      },
    });
  }
  return (
    <>
      <Head title="Pengaturan akun" />
      <AppShell>
        <main className="mx-auto w-full max-w-7xl space-y-5 p-3 text-left sm:p-5 lg:p-6">
          <header className="space-y-1">
            <h1 className="text-2xl font-semibold tracking-tight">Pengaturan akun</h1>
            <p className="text-muted-foreground text-sm">
              Kelola profil, dokumen, dan PIN Anda. Kolom bertanda * wajib diisi.
            </p>
          </header>
          <div className="grid items-start gap-5 xl:grid-cols-[15rem_minmax(0,1fr)]">
            <aside className="min-w-0 rounded-xl border bg-card p-2 xl:sticky xl:top-5">
              <div className="flex items-center gap-3 border-b px-2 py-3">
                <img className="size-12 shrink-0 rounded-full object-cover ring-1 ring-border" src={photoUrl} alt="Foto profil" />
                <div className="min-w-0">
                  <p className="break-words text-sm font-semibold">{profile.full_name}</p>
                  <p className="text-sm text-muted-foreground">{profile.position}</p>
                </div>
              </div>
              <form className="space-y-2 border-b py-3 px-2" onSubmit={event=>{
                event.preventDefault();
                const target=event.currentTarget;
                if(photoBusy)return;
                setPhotoBusy(true);
                setPhotoError("");
                router.post("/dashboard/account-settings/photo",new FormData(target),{
                  preserveScroll:true, forceFormData:true,
                  onSuccess:()=>target.reset(),
                  onError:e=>setPhotoError(String(e.photo || "Foto gagal disimpan.")),
                  onFinish:()=>setPhotoBusy(false)
                });
              }}>
                <Label htmlFor="profile-photo">Foto profil</Label>
                <input id="profile-photo" type="file" name="photo" required accept="image/jpeg,image/png,image/webp" className="block w-full min-w-0 truncate rounded-lg border border-dashed p-2 text-xs file:mr-2 file:cursor-pointer file:font-medium file:text-primary"/>
                <p className="text-xs text-muted-foreground">JPG, PNG, atau WebP hingga 4 MB. Foto disimpan maksimal 500 KB.</p>
                {photoError && <p role="alert" className="text-xs text-destructive">{photoError}</p>}
                <Button className="w-full" variant="outline" type="submit" disabled={photoBusy}><Save aria-hidden/>{photoBusy?"Mengunggah…":"Simpan foto"}</Button>
              </form>
              <nav
                aria-label="Bagian pengaturan"
                className="flex gap-1 overflow-x-auto pt-2 xl:flex-col"
              >
                {Object.entries(sections).map(([id, [Icon, title]]) =>
                  id === "jabatan" && !Object.keys(profile.promotion_dates).length ? null : (
                    <a
                      key={id}
                      href={"#" + id}
                      className="flex shrink-0 items-center gap-2.5 rounded-lg px-3 py-2.5 text-sm font-medium hover:bg-muted focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-primary"
                    >
                      <Icon className="size-4 text-muted-foreground" aria-hidden />
                      {title}
                    </a>
                  ),
                )}
              </nav>
            </aside>
            <div className="min-w-0 space-y-5">
              <form onSubmit={submit} className="space-y-5">
                <Card id="identitas" className="scroll-mt-20 gap-0 py-0">
                  <SectionHeading section="identitas" />
                  <CardContent className="p-4 sm:p-5 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    <div className="space-y-2">
                      <Label>Jabatan</Label>
                      <Input value={profile.position ?? "—"} readOnly />
                    </div>
                    <div className="space-y-2">
                      <Label htmlFor="batch">Batch</Label>
                      {profile.batch && profile.batch > 0 ? (
                        <Input id="batch" value={profile.batch} readOnly />
                      ) : (
                        <Input id="batch" name="batch" type="number" min={1} max={26} required />
                      )}
                    </div>
                    <div className="space-y-2">
                      <Label>Kode Medis</Label>
                      <Input value={profile.medical_code || "Dibuat saat disimpan"} readOnly />
                    </div>
                    {profile.specialist && (
                      <div className="space-y-2">
                        <Label htmlFor="specialist_degrees">Gelar Spesialis *</Label>
                        <Input
                          id="specialist_degrees"
                          name="specialist_degrees"
                          defaultValue={profile.specialist_degrees ?? ""}
                          placeholder="Sp. B, Sp. OG"
                          required
                          maxLength={255}
                        />
                        <p className="text-muted-foreground text-sm">
                          Pisahkan setiap gelar dengan koma.
                        </p>
                      </div>
                    )}
                    {(
                      [
                        ["full_name", "Nama Medis", profile.full_name, "text"],
                        ["joined", "Tanggal Masuk", profile.joined, "date"],
                        ["citizen_id", "Citizen ID", profile.citizen_id, "text"],
                        ["phone", "No HP IC", profile.phone, "tel"],
                        ["birth", "Tanggal Lahir IC", profile.birth, "date"],
                      ] as const
                    ).map(([name, label, value, type]) => (
                      <div key={name} className="space-y-2">
                        <Label htmlFor={name}>
                          {label} <span className="text-destructive">*</span>
                        </Label>
                        {name === "citizen_id" ? (
                          <Input
                            id={name}
                            name={name}
                            defaultValue={value ?? ""}
                            required
                            minLength={6}
                            maxLength={30}
                            autoCapitalize="characters"
                            pattern="(?=.*[A-Za-z])[A-Za-z0-9]{6,30}"
                            title="Gunakan 6–30 huruf dan angka dengan minimal satu huruf."
                            onInput={(event) => {
                              const input = event.currentTarget;
                              input.value = input.value.replace(/[^a-z0-9]/gi, "").toUpperCase();
                            }}
                          />
                        ) : (
                          <Input
                            id={name}
                            name={name}
                            type={type}
                            defaultValue={value ?? ""}
                            required
                          />
                        )}
                      </div>
                    ))}
                    <div className="space-y-2">
                      <Label htmlFor="gender">Jenis Kelamin *</Label>
                      <FormSelect
                        id="gender"
                        name="gender"
                        defaultValue={profile.gender ?? ""}
                        required
                        className={nativeSelectClass()}
                      >
                        <option value="">Pilih</option>
                        <option>Laki-laki</option>
                        <option>Perempuan</option>
                      </FormSelect>
                    </div>
                  </CardContent>
                </Card>
                <Card id="dokumen" className="scroll-mt-20 gap-0 py-0">
                  <SectionHeading section="dokumen" />
                  <CardContent className="p-4 sm:p-5 grid gap-4 md:grid-cols-2">
                    {Object.entries(documents).map(([name, label]) => (
                      <div
                        key={name}
                        className="flex min-w-0 flex-col gap-2 rounded-lg border p-3 [&>span:last-child]:mt-auto"
                      >
                        <Label htmlFor={name}>
                          {label}
                          {profile.required_documents.includes(name) && " *"}
                        </Label>
                        {profile.documents.includes(name) && (
                          <div className="flex flex-wrap items-center gap-2 text-sm">
                            {profile.available_documents.includes(name) ? (
                              <a
                                className="text-primary underline"
                                href={`/dashboard/account-settings/documents/${name}`}
                                target="_blank"
                                rel="noreferrer"
                              >
                                Lihat dokumen
                              </a>
                            ) : (
                              <span className="text-muted-foreground">
                                Berkas lama belum tersedia. Unggah ulang untuk mengganti.
                              </span>
                            )}
                            {!profile.required_documents.includes(name) && (
                              <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={!!files[name]}
                                onClick={() =>
                                  setRemoved((old) =>
                                    old.includes(name)
                                      ? old.filter((n) => n !== name)
                                      : [...old, name],
                                  )
                                }
                              >
                                {removed.includes(name) ? "Batalkan hapus" : "Hapus dokumen"}
                              </Button>
                            )}
                          </div>
                        )}
                        <Input
                          id={name}
                          type="file"
                          accept="image/jpeg,image/png"
                          required={
                            profile.required_documents.includes(name) &&
                            !profile.documents.includes(name)
                          }
                          onChange={(e) => {
                            const file = e.target.files?.[0];
                            setFiles((old) => {
                              const next = { ...old };
                              if (file) next[name] = file;
                              else delete next[name];
                              return next;
                            });
                            if (file) setRemoved((old) => old.filter((n) => n !== name));
                          }}
                        />
                      </div>
                    ))}
                  </CardContent>
                </Card>
                <Card id="sertifikat" className="scroll-mt-20 gap-0 py-0">
                  <SectionHeading section="sertifikat" />
                  <CardContent className="p-4 sm:p-5 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                    {Object.entries(dateFields).map(([name, label]) => {
                      const validity = name.startsWith("sertifikat_heli_valid_");
                      const document = validity
                        ? "sertifikat_heli"
                        : name.slice("tanggal_dikeluarkan_".length);
                      if (
                        removed.includes(document) ||
                        (!validity &&
                          !profile.documents.includes(document) &&
                          !files[document] &&
                          !profile.dates[name])
                      )
                        return null;
                      const required =
                        !!files[document] ||
                        (validity &&
                          !!(
                            dates.sertifikat_heli_valid_from || dates.sertifikat_heli_valid_until
                          ));
                      return (
                        <div className="space-y-2" key={name}>
                          <Label htmlFor={name}>
                            {label}
                            {required && " *"}
                          </Label>
                          <Input
                            id={name}
                            name={name}
                            type="date"
                            required={required}
                            value={dates[name] ?? ""}
                            min={
                              name === "sertifikat_heli_valid_until"
                                ? dates.sertifikat_heli_valid_from || undefined
                                : undefined
                            }
                            onChange={(event) => setDates({ ...dates, [name]: event.target.value })}
                          />
                        </div>
                      );
                    })}
                  </CardContent>
                </Card>
                {Object.keys(profile.promotion_dates).length > 0 && (
                  <Card id="jabatan" className="scroll-mt-20 gap-0 py-0">
                    <SectionHeading section="jabatan" />
                    <CardContent className="p-4 sm:p-5 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                      {Object.entries(profile.promotion_dates).map(([name, value]) => (
                        <div key={name} className="space-y-2">
                          <Label htmlFor={name}>{promotionLabels[name]} *</Label>
                          <Input
                            id={name}
                            name={name}
                            type="date"
                            required
                            defaultValue={value ?? ""}
                          />
                        </div>
                      ))}
                    </CardContent>
                  </Card>
                )}
                <Card id="tambahan" className="scroll-mt-20 gap-0 py-0">
                  <SectionHeading section="tambahan" />
                  <CardContent className="p-4 sm:p-5 space-y-4">
                    <datalist id="account-document-names">
                      {suggestions.map((name) => (
                        <option key={name} value={name} />
                      ))}
                    </datalist>
                    {extras.map((id, index) => (
                      <fieldset
                        key={id}
                        className="grid gap-3 rounded-lg border p-4 sm:grid-cols-2"
                      >
                        <legend className="px-1 text-sm font-medium">Dokumen {index + 1}</legend>
                        <label className="grid gap-2 text-sm">
                          Nama dokumen
                          <Input
                            name="academy_names[]"
                            list="account-document-names"
                            required
                            maxLength={255}
                            pattern=".*\S.*"
                          />
                        </label>
                        <label className="grid min-w-0 gap-2 text-sm">
                          Gambar dokumen
                          <Input
                            name="academy_files[]"
                            type="file"
                            required
                            accept="image/jpeg,image/png"
                          />
                        </label>
                        <Button
                          type="button"
                          variant="outline"
                          className="justify-self-start"
                          disabled={busy}
                          onClick={() => setExtras((rows) => rows.filter((row) => row !== id))}
                        >
                          Hapus baris
                        </Button>
                      </fieldset>
                    ))}
                    <Button
                      type="button"
                      variant="outline"
                      disabled={busy || extras.length >= 10}
                      onClick={() => {
                        const id = nextExtra.current++;
                        setExtras((rows) => [...rows, id]);
                      }}
                    >
                      <Plus aria-hidden />
                      Tambah dokumen
                    </Button>
                  </CardContent>
                </Card>
                <Card id="keamanan" className="scroll-mt-20 gap-0 py-0">
                  <SectionHeading section="keamanan" />
                  <CardContent className="p-4 sm:p-5 grid gap-4 sm:grid-cols-3">
                    {[
                      ["old_pin", "PIN Lama"],
                      ["new_pin", "PIN Baru"],
                      ["confirm_pin", "Konfirmasi PIN"],
                    ].map(([name, label]) => (
                      <div key={name} className="space-y-2">
                        <Label htmlFor={name}>{label}</Label>
                        <Input
                          id={name}
                          name={name}
                          type="password"
                          inputMode="numeric"
                          pattern="[0-9]{4}"
                          maxLength={4}
                          autoComplete={name === "old_pin" ? "current-password" : "new-password"}
                        />
                      </div>
                    ))}
                  </CardContent>
                </Card>
                <div className="sticky bottom-2 z-10 flex flex-wrap items-center justify-between gap-3 rounded-xl border bg-card p-3 shadow-md sm:px-5">
                  <div className="min-w-0 flex-1 text-sm">
                    {Object.keys(errors).length ? (
                      <div
                        role="alert"
                        className="flex max-h-28 gap-2 overflow-auto text-destructive"
                      >
                        <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
                        <div>
                          {[...new Set(Object.values(errors))].map((message) => (
                            <p key={message}>{message}</p>
                          ))}
                        </div>
                      </div>
                    ) : busy && upload !== null ? (
                      <progress
                        className="w-full"
                        value={upload}
                        max={100}
                        aria-label="Progres unggahan"
                      />
                    ) : status && !busy ? (
                      <p role="status" className="flex items-center gap-2">
                        <CheckCircle2 aria-hidden className="size-4 shrink-0 text-emerald-600" />
                        {status}
                      </p>
                    ) : (
                      <span className="text-muted-foreground">Profil dan dokumen</span>
                    )}
                  </div>
                  <Button type="submit" disabled={busy}>
                    <Save aria-hidden />
                    {busy ? "Menyimpan…" : "Simpan perubahan"}
                  </Button>
                </div>
              </form>
              <Card id="arsip" className="scroll-mt-20 gap-0 py-0">
                <SectionHeading section="arsip" />
                <CardContent className="p-4 sm:p-5 space-y-4">
                  {profile.academy_documents.map((doc) => (
                    <AcademyDocumentForm key={doc.id} document={doc} />
                  ))}
                  <AcademyDocumentForm />
                </CardContent>
              </Card>
            </div>
          </div>
        </main>
      </AppShell>
    </>
  );
}

function AcademyDocumentForm({
  document,
}: {
  document?: { id: string; name: string; available: boolean };
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const base = "/dashboard/account-settings/academy-documents";
  const url = document ? `${base}/${encodeURIComponent(document.id)}` : base;
  function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const element = event.currentTarget;
    setBusy(true);
    setError("");
    router.post(url, new FormData(element), {
      forceFormData: true,
      preserveScroll: true,
      onSuccess: () => {
        if (!document) element.reset();
        else {
          const file = element.querySelector<HTMLInputElement>('input[type="file"]');
          if (file) file.value = "";
        }
      },
      onError: (errors) => setError(Object.values(errors).join(" ")),
      onFinish: () => setBusy(false),
    });
  }
  return (
    <form onSubmit={save} className="space-y-3 rounded-lg border p-4">
      {document &&
        (document.available ? (
          <a className="text-primary text-sm underline" href={url} target="_blank" rel="noreferrer">
            Lihat dokumen
          </a>
        ) : (
          <p className="text-muted-foreground text-sm">
            Berkas lama belum tersedia. Unggah ulang untuk mengganti.
          </p>
        ))}
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-2">
          <Label>Nama Dokumen</Label>
          <Input
            name="name"
            list="account-document-names"
            defaultValue={document?.name ?? ""}
            required
            maxLength={255}
          />
        </div>
        <div className="space-y-2">
          <Label>{document ? "Ganti Gambar (opsional)" : "Gambar"}</Label>
          <Input name="file" type="file" accept="image/jpeg,image/png" required={!document} />
        </div>
      </div>
      {error && (
        <p role="alert" className="text-destructive text-sm">
          {error}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={busy}>
          {document ? "Simpan Dokumen" : "Tambah Dokumen"}
        </Button>
        {document && (
          <Button
            type="button"
            variant="destructive"
            disabled={busy}
            onClick={() => {
              if (confirm("Hapus dokumen ini?"))
                router.post(`${url}/delete`, {}, { preserveScroll: true });
            }}
          >
            Hapus
          </Button>
        )}
      </div>
    </form>
  );
}
