import { HospitalName } from '@/components/hospital';
import { HospitalPicker } from '@/components/hospital';
import { FormSelect } from '@/components/form-select';
import { nativeSelectClass } from '@/components/ui/select';
import { ApplicantChat } from '@/components/recruitment-chat';
import { Head, Link, useForm } from '@inertiajs/react';
import { ClipboardList, FileCheck } from 'lucide-react';
import { useEffect, useState, type SyntheticEvent } from 'react';

import { FileUploadCompact } from '@/components/examples/c-file-upload-3';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';

type Staff = { document_types:string[]; id:number; name:string; phone:string; gender:string; division:string; joined:string; city_duration:string; online_schedule:string; duty_duration:string; batch:number|null };
type Question = { id:number; text:string };
type Props = { draft_id?:string; track:string; assistant:boolean; stage:'access'|'form'|'instructions'|'assessment'|'done'|'closed'; closed_message?:string|null; next?:string|null; name?:string; citizen?:string; identity?:Staff|null; questions?:Question[]; applicant_id?:number };
const base = (track:string) => '/public/recruitment/'+track;
const selectClass = 'border-input bg-background h-10 w-full rounded-lg border px-3 text-sm';

function Access({track,assistant}:Props) {
    const form = useForm({name:'',citizen:''});
    const [match,setMatch] = useState<{citizen_id:string; full_name:string; documents_complete:boolean}|null>(null);
    const [selected,setSelected] = useState('');
    useEffect(() => {
        const citizen = form.data.citizen.trim();
        setMatch(null);
        if (!assistant || citizen.length < 6 || citizen === selected) return;
        const controller = new AbortController();
        const timer = window.setTimeout(async () => {
            try {
                const response = await fetch('/ajax/search_recruitment_user.php?q='+encodeURIComponent(citizen), {signal:controller.signal});
                if (!response.ok) return;
                const data = await response.json();
                if (!controller.signal.aborted) setMatch(Array.isArray(data.items) ? data.items[0] ?? null : null);
            } catch { /* A later input can retry the search. */ }
        }, 600);
        return () => { window.clearTimeout(timer); controller.abort(); };
    }, [assistant, form.data.citizen, selected]);
    return <Card><CardContent><form className="space-y-4" onSubmit={e=>{e.preventDefault();form.post(base(track));}}>
        <h2 className="font-semibold">Verifikasi Akses Recruitment</h2>
        <div className="space-y-2"><Label htmlFor="name">Nama IC *</Label><Input id="name" required maxLength={150} value={form.data.name} onChange={e=>form.setData('name',e.target.value)} />
            {form.errors.name && <p className="text-destructive text-sm">{form.errors.name}</p>}</div>
        <div className="space-y-2"><Label htmlFor="citizen">Citizen ID *</Label><Input id="citizen" required maxLength={50} autoComplete="off" value={form.data.citizen}
            onChange={e=>{setSelected('');form.setData('citizen',e.target.value.toUpperCase());}} placeholder="Contoh ABC12345" />
            {match && <Button variant="ghost" type="button" className="h-auto min-w-0 justify-start whitespace-normal p-0 border-input hover:bg-muted block w-full rounded-lg border p-3 text-left text-sm"
                onClick={()=>{setSelected(match.citizen_id);form.setData({name:match.full_name,citizen:match.citizen_id});setMatch(null);}}>
                <span className="block font-medium">{match.full_name}</span>
                <span className="text-muted-foreground">{match.citizen_id} · {match.documents_complete ? 'Dokumen lengkap' : 'Dokumen belum lengkap'}</span>
            </Button>}
            {form.errors.citizen && <p className="text-destructive text-sm">{form.errors.citizen}</p>}</div>
        {assistant && <p className="text-muted-foreground text-sm">Jalur ini memerlukan akun EMS aktif dengan dokumen lengkap.</p>}
        <Button type="submit" disabled={form.processing}>Lanjutkan</Button>
    </form></CardContent></Card>;
}

const draftKey = (track:string) => 'ems-application-'+document.documentElement.dataset.hospital+'-'+track;
const essayFields = ['experience','other_responsibility','motivation','work_principle','academy_ready','rule_commitment'] as const;
function clearDrafts(track:string) {
    try {
        sessionStorage.removeItem(draftKey(track));
        const prefix = 'ems-recruitment-assessment-'+document.documentElement.dataset.hospital+'-'+track+'-';
        for (const key of Object.keys(sessionStorage)) {
            if (key.startsWith(prefix)) sessionStorage.removeItem(key);
        }
    } catch { /* Storage may be disabled. */ }
}

function Application({track,assistant,name='',citizen='',identity,draft_id}:Props) {
    const draftFields=assistant ? essayFields : [...essayFields,'city_duration','online_schedule','duty_duration'] as const;
    const [draft] = useState(() => {
        try {
            const saved = JSON.parse(sessionStorage.getItem(draftKey(track)) || 'null');
            if (draft_id && saved?.id === draft_id && saved.expires > Date.now()) {
                return Object.fromEntries(draftFields.filter(key => typeof saved.fields[key] === 'string')
                    .map(key => [key, String(saved.fields[key])]));
            }
        } catch { /* A missing or unreadable draft starts a new form. */ }
        return {};
    });
    const form = useForm({
        name:identity?.name ?? name, gender:identity?.gender ?? '', phone:identity?.phone ?? '',
        age:'', experience:'', city_duration:identity?.city_duration ?? '', online_schedule:identity?.online_schedule ?? '',
        other_responsibility:'', motivation:'',work_principle:'',academy_ready:'',rule_commitment:'',
        duty_duration:identity?.duty_duration ?? '', ...draft,
        verified_user_id:identity?.id ?? null, batch_display:identity?.batch?.toString() ?? '',
        ktp_ic:null as File|null, skb:null as File|null, sim:null as File|null,
    });
    const [saved,setSaved] = useState(false);
    useEffect(() => {
        if (!draft_id || form.processing) return;
        const fields = Object.fromEntries(draftFields.map(key => [key,form.data[key]]));
        try {
            if (Object.values(fields).some(Boolean)) {
                sessionStorage.setItem(draftKey(track),JSON.stringify({id:draft_id,expires:Date.now()+3600000,fields}));
                setSaved(true);
            } else {
                sessionStorage.removeItem(draftKey(track));
                setSaved(false);
            }
        } catch { setSaved(false); }
    },[track,draft_id,form.data,form.processing]);
    const minimums:Record<string,number> = {experience:80,other_responsibility:30,motivation:120,work_principle:120};
    const textFields = [
        ['experience','Pengalaman Medis / EMS',true],['city_duration',assistant?'Lama di RS':'Lama di Kota IME',false],
        ['online_schedule','Jam Biasanya Online',true],['other_responsibility',assistant?'Tanggung Jawab di Kota / Instansi Lain':'Tanggung Jawab di Kota Lain',true],
        ['duty_duration',assistant?'Perkiraan Waktu Duty / Monitoring':'Perkiraan Waktu Duty',false],['motivation',assistant?'Alasan Ingin Bergabung sebagai Asisten Manager':'Alasan Bergabung',true],
        ['work_principle',assistant?'Prinsip Kerja Saat Mengelola Tim dan SOP':'Prinsip Kerja',true],
    ] as const;
    const keyDocs = [['ktp_ic','KTP IC'],['skb','SKB'],['sim','SIM']] as const;
    const [notice,setNotice] = useState('');
    function requireTyping(e:SyntheticEvent) {
        const field=e.target;
        if (!(field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement) || field.type==='file' || field.readOnly) return;
        if (assistant && !(field instanceof HTMLTextAreaElement)) return;
        e.preventDefault();
        setNotice('Ketik jawaban langsung pada formulir pendaftaran.');
    }
    const missing=keyDocs.filter(([key])=>!form.data[key]).map(([,label])=>label);
    return <Card><CardContent><form className="space-y-6" onInput={()=>setNotice('')} onPaste={requireTyping} onCopy={requireTyping} onCut={requireTyping} onDrop={requireTyping}
        onSubmit={e=>{
            e.preventDefault();
            if (form.processing) return;
            if (!assistant && missing.length) {setNotice('Lengkapi dokumen '+missing.join(', ')+'.');return;}
            for(const [key,label] of textFields) {
                const minimum = assistant ? minimums[key] : 1;
                if (minimum && Array.from(form.data[key].trim()).length<minimum) {
                    setNotice(label+' minimal '+minimum+' karakter.');
                    document.getElementById(key)?.focus();
                    return;
                }
            }
            setNotice('');
            form.post(base(track)+'/form',{forceFormData:true,onSuccess:()=>clearDrafts(track)});
        }}>
        <section className="space-y-4"><h2 className="font-semibold">Identitas Dasar</h2>
            <div className="grid gap-4 sm:grid-cols-2">
                <div className="space-y-2"><Label>Nama IC *</Label><Input required maxLength={150} readOnly={assistant} value={form.data.name} onChange={e=>form.setData('name',e.target.value)} /></div>
                <div className="space-y-2"><Label>Citizen ID</Label><Input readOnly value={citizen} /></div>
                <div className="space-y-2"><Label>Umur OOC *</Label><Input required type="number" min={1} max={120} value={form.data.age} onChange={e=>form.setData('age',e.target.value)} /></div>
                <div className="space-y-2"><Label>Jenis Kelamin *</Label><FormSelect required disabled={assistant} className={nativeSelectClass(selectClass)} value={form.data.gender} onValueChange={selectedValue => form.setData('gender',selectedValue)}>
                    <option value="">Pilih jenis kelamin</option><option>Laki-laki</option><option>Perempuan</option></FormSelect></div>
                <div className="space-y-2"><Label>Nomor Telepon IC *</Label><Input required type="tel" maxLength={30} readOnly={assistant} value={form.data.phone} onChange={e=>form.setData('phone',e.target.value)} /></div>
                {assistant && <div className="space-y-2"><Label>Batch</Label><Input readOnly value={identity?.batch ?? 'Tanpa Batch'} /></div>}
                {assistant && <><div><Label>Divisi</Label><p>{identity?.division || 'Belum tercatat'}</p></div>
                    <div><Label>Tanggal masuk</Label><p>{identity?.joined || 'Belum tercatat'}</p></div></>}
            </div>
        </section>
        <section className="space-y-4 border-t pt-5"><h2 className="font-semibold">Pengalaman dan Komitmen</h2>
            <p className="text-muted-foreground text-sm">Ketik jawaban secara langsung. Salin, tempel, dan seret teks dinonaktifkan untuk jawaban tertulis.</p>
            {saved && <p className="text-muted-foreground text-sm">Draf jawaban tersimpan di tab ini selama satu jam. Identitas dan berkas tidak disimpan dalam draf.</p>}
            {textFields.map(([key,label,multiline])=>{
                const readonly = assistant && ['city_duration','online_schedule','duty_duration'].includes(key);
                const min = assistant ? minimums[key] : undefined;
                return <div key={key} className="space-y-2"><Label htmlFor={key}>{label} *</Label>
                    {multiline ? <Textarea id={key} required minLength={min} maxLength={key==='online_schedule'?150:10000} readOnly={readonly} value={form.data[key]} onChange={e=>form.setData(key,e.target.value)} />
                        : <Input id={key} required maxLength={key==='city_duration'?100:150} readOnly={readonly} value={form.data[key]} onChange={e=>form.setData(key,e.target.value)} />}
                    {min && <p className="text-muted-foreground text-xs">{Array.from(form.data[key].trim()).length} karakter · minimal {min}</p>}</div>;
            })}
            {([['academy_ready',assistant?'Bersedia Mengikuti Masa Probation?':'Bersedia Mengikuti Medical Academy?'],['rule_commitment',assistant?'Siap Mengikuti SOP dan Aturan Divisi':'Siap Mengikuti Aturan dan Etika']] as const).map(([key,label])=>
                <div key={key} className="space-y-2"><Label>{label} *</Label><FormSelect required className={nativeSelectClass(selectClass)} value={form.data[key]} onValueChange={selectedValue => form.setData(key,selectedValue)}>
                    <option value="">Pilih jawaban</option><option value="ya">Ya</option><option value="tidak">Tidak</option></FormSelect></div>)}
        </section>
        {!assistant && <section className="space-y-4 border-t pt-5"><h2 className="font-semibold">Lampiran Dokumen</h2>
            {keyDocs.map(([key,label])=><div key={key} className="space-y-2"><Label>{label} *</Label>
                <FileUploadCompact accept="image/png,image/jpeg" maxSize={1024*1024}
                    buttonLabel="Pilih file" emptyText="JPG atau PNG maksimal 1 MB" onFilesChange={files=>{
                        setNotice(''); const file=files[0]?.file; form.setData(key,file instanceof File ? file : null);
                    }} /></div>)}</section>}
        {assistant && <section className="space-y-3 border-t pt-5">
            <h2 className="font-semibold">Dokumen akun EMS</h2>
            <ul className="grid gap-2 text-sm sm:grid-cols-2">
                {[...keyDocs,['kta','KTA']].map(([key,label])=><li key={key} className="flex justify-between rounded-lg border p-3">
                    {label}{identity?.document_types?.includes(key) ? <span>Tercatat</span> : <span className="text-destructive">Belum lengkap</span>}
                </li>)}
            </ul>
            {identity?.document_types?.length !== 4 && <p role="alert" className="text-sm">Lengkapi dokumen di akun EMS sebelum mengirim pendaftaran.</p>}
        </section>}
        {notice && <p role="alert" className="text-destructive text-sm">{notice}</p>}
        {form.progress && <progress aria-label="Progres unggah" className="w-full" value={form.progress.percentage} max={100}/>}
        {Object.entries(form.errors).map(([key,error])=><p key={key} className="text-destructive text-sm">{error}</p>)}
        <Button type="submit" disabled={form.processing || (assistant && identity?.document_types?.length !== 4)}>{form.processing?'Mengirim…':'Kirim Pendaftaran'}</Button>
    </form></CardContent></Card>;
}

function Instructions({track}:Props) {
    const form=useForm({});
    return <Dialog open><DialogContent showCloseButton={false}>
        <DialogHeader><DialogTitle>Petunjuk Pengisian</DialogTitle>
            <DialogDescription>Baca petunjuk sebelum memulai assessment.</DialogDescription></DialogHeader>
        <ul className="text-muted-foreground list-disc space-y-2 pl-5 text-sm">
            <li>Jawab semua pertanyaan dengan Ya atau Tidak. Jawaban tidak dapat diubah setelah dikirim.</li>
            <li>Jawaban sementara tersimpan di tab ini sampai dikirim.</li>
            <li>Tidak ada jawaban benar atau salah.</li>
            <li>Jawablah dengan jujur sesuai kondisi Anda.</li>
            <li>Kerjakan dengan tenang, tidak perlu terburu-buru.</li>
        </ul>
        <DialogFooter><Link className={buttonVariants({variant:'outline'})} href={base(track)}>Kembali</Link>
            <Button disabled={form.processing} onClick={()=>form.post(base(track)+'/assessment/start')}>Saya Mengerti dan Mulai</Button></DialogFooter>
    </DialogContent></Dialog>;
}

function Assessment({track,questions=[],applicant_id}:Props) {
    const draftKey='ems-recruitment-assessment-'+document.documentElement.dataset.hospital+'-'+track+'-'+applicant_id;
    const [initialAnswers]=useState<Record<string,string>>(()=>{
        try {
            const saved=JSON.parse(sessionStorage.getItem(draftKey) || '{}') as Record<string,unknown>;
            return Object.fromEntries(questions.filter(q=>saved[q.id]==='ya' || saved[q.id]==='tidak').map(q=>[q.id,saved[q.id] as string]));
        } catch { return {}; }
    });
    const form=useForm({answers:initialAnswers});
    useEffect(()=>{
        try { sessionStorage.setItem(draftKey,JSON.stringify(form.data.answers)); } catch { /* Storage can be unavailable. */ }
    },[draftKey,form.data.answers]);
    const answered=Object.keys(form.data.answers).length;
    const remaining=questions.filter(q=>!form.data.answers[q.id]);
    const jump=()=>document.querySelector<HTMLInputElement>('#assessment-'+remaining[0]?.id+' input')?.focus();
    return <Card><CardContent><form className="space-y-5" onSubmit={e=>{e.preventDefault();if(form.processing || !questions.length)return;if(remaining.length){jump();return;}form.post(base(track)+'/assessment',{onSuccess:()=>{
        try { sessionStorage.removeItem(draftKey); } catch { /* Storage can be unavailable. */ }
    }});}}>
        <h2 className="font-semibold">Assessment Kandidat</h2>
        <p className="text-muted-foreground text-sm">Jawab sesuai kondisi Anda. {answered} dari {questions.length} pertanyaan terjawab.</p>
        <div className="bg-muted h-2 overflow-hidden rounded-full"><div className="bg-primary h-full" style={{width:(answered/Math.max(1,questions.length)*100)+'%'}} /></div>
        {questions.map((q,i)=><fieldset key={q.id} id={'assessment-'+q.id} disabled={form.processing} className="space-y-3 border-b pb-4"><legend className="font-medium">{i+1}. {q.text}</legend>
            <div className="flex gap-4">{['ya','tidak'].map(a=><label key={a} className={'flex cursor-pointer items-center gap-2 rounded-lg border px-4 py-2 '+(form.data.answers[q.id]===a?'border-primary bg-primary/10':'')}>
                <input type="radio"  required name={'q'+q.id} checked={form.data.answers[q.id]===a} onChange={()=>form.setData('answers',{...form.data.answers,[q.id]:a})} />{a==='ya'?'Ya':'Tidak'}</label>)}</div>
        </fieldset>)}
        {form.errors.answers && <p className="text-destructive text-sm">{form.errors.answers}</p>}
        {remaining.length>0 && <Button type="button" variant="outline" onClick={jump}>Ke soal yang belum dijawab ({remaining.length})</Button>}
        <Button type="submit" disabled={form.processing || !questions.length || answered!==questions.length}>{form.processing?'Mengirim…':'Kirim Jawaban'}</Button>
    </form></CardContent></Card>;
}

export default function PublicRecruitment(props:Props) {
    const {track,assistant,stage}=props;
    const title=assistant?'Pendaftaran Calon Asisten Manager':'Pendaftaran Calon Medis';
    const reset=useForm({});
    useEffect(()=>{
        if (stage==='closed' || stage==='done' || (stage==='access' && !props.next)) clearDrafts(track);
    },[stage,track,props.next]);
    const restart = (target:string) => {
        reset.post(base(target)+'/reset',{onSuccess:()=>clearDrafts(target)});
    };
    return <main className="bg-background min-h-svh px-3 py-6 sm:px-6 sm:py-12"><Head title={title} />
        <div className="mx-auto max-w-3xl space-y-5">
            {(stage === 'access' || stage === 'closed') && <HospitalPicker destination={assistant ? 'assistant-manager' : 'medical'} />}
            <div className="flex items-start gap-3"><span className="bg-primary/10 text-primary flex size-11 shrink-0 items-center justify-center rounded-xl"><ClipboardList className="size-5" /></span>
                <div><h1 className="text-xl font-semibold sm:text-2xl">{title}</h1><p className="text-muted-foreground text-sm">Recruitment Portal · <HospitalName /> Hospital</p></div></div>
            {stage==='access' && (props.next ? <Card><CardContent className="space-y-3"><p className="text-muted-foreground">Sesi pendaftaran sebelumnya tersedia.</p>
                <Link className={buttonVariants()} href={props.next}>Lanjutkan Pendaftaran</Link></CardContent></Card> : <Access {...props} />)}
            {stage==='closed' && <div className="grid gap-4 md:grid-cols-2">
                <Card className="bg-primary text-primary-foreground md:row-span-2"><CardContent className="space-y-5">
                    <p className="text-sm"><HospitalName /> Hospital · Emergency Medical System</p>
                    <h2 className="text-2xl font-semibold">Pendaftaran Sementara Ditutup</h2>
                    <p className="text-sm leading-6">Akses pendaftaran sedang dinonaktifkan oleh tim rekrutmen. Silakan pantau pengumuman resmi untuk informasi pembukaan berikutnya.</p>
                    <dl className="space-y-4 border-t border-current/25 pt-5 text-sm">
                        <div><dt className="font-semibold">Status portal</dt><dd>Pendaftaran baru belum tersedia.</dd></div>
                        <div><dt className="font-semibold">Proses kandidat lama</dt><dd>Tim tetap dapat meninjau data yang sudah masuk.</dd></div>
                        <div><dt className="font-semibold">Informasi berikutnya</dt><dd>Tunggu pengumuman resmi dari <HospitalName /> Hospital.</dd></div>
                    </dl>
                </CardContent></Card>
                <Card><CardContent className="space-y-2">
                    <span className="bg-muted inline-flex rounded-full px-3 py-1 text-xs font-medium">Portal Closed</span>
                    <h2 className="font-semibold">Pengumuman Resmi</h2>
                    <p className="text-muted-foreground whitespace-pre-line">{props.closed_message?.trim() || (assistant ? 'Pendaftaran Calon Asisten Manager (General Affair) saat ini belum dibuka. Silakan menunggu informasi selanjutnya.' : 'Pendaftaran Medis saat ini belum dibuka. Silakan menunggu informasi selanjutnya.')}</p>
                </CardContent></Card>
                <Card><CardContent className="space-y-2">
                    <h2 className="font-semibold">Apa yang Perlu Dilakukan?</h2>
                    <p className="text-muted-foreground">Tidak perlu melakukan pendaftaran ulang selama portal ditutup. Akses akan tersedia kembali saat admin membuka portal.</p>
                    <Button className="h-auto whitespace-normal" disabled={reset.processing} onClick={()=>restart('assistant-manager')}>
                        Hapus sesi dan buka jalur Asisten Manager
                    </Button>
                </CardContent></Card>
            </div>}
            {stage==='form' && <Application key={props.draft_id} {...props} />}
            {stage==='instructions' && <Instructions {...props} />}
            {stage==='assessment' && <Assessment {...props} />}
            {stage==='done' && <Card><CardContent className="space-y-3"><FileCheck className="text-primary size-6" />
                <h2 className="font-semibold">Terima kasih, pendaftaran sudah tercatat</h2>
                <p>Tim rekrutmen akan meninjau formulir, dokumen, dan jawaban Anda. Pantau pengumuman resmi IME untuk informasi tahap berikutnya.</p>
                <a className={buttonVariants()} href="https://discord.gg/imeroleplay">Buka Discord IME</a>
                <p className="text-muted-foreground text-sm">Menghapus sesi di perangkat ini tidak menghapus pendaftaran yang sudah dikirim. Anda tidak perlu mendaftar ulang.</p></CardContent></Card>}
            {stage!=='access' && stage!=='closed' && <Button variant="outline" disabled={reset.processing} onClick={()=>restart(track)}>{stage==='done'?'Hapus sesi dan kembali ke awal':'Ganti Citizen ID'}</Button>}
            {stage==='access' && props.next && <Button variant="outline" onClick={()=>restart(track)}>Ganti Citizen ID</Button>}
            <div className="flex flex-wrap gap-4 text-sm"><Link className="text-muted-foreground underline" href={base(assistant?'medical':'assistant-manager')}>{assistant?'Recruitment Medis':'Recruitment Asisten Manager'}</Link>
                <Link className="text-muted-foreground underline" href="/login">Login</Link></div>
        </div>
        {stage!=='access' && stage!=='closed' && <ApplicantChat track={track} />}
    </main>;
}
