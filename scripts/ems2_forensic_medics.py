"""Fields safe to project for forensic staff without changing local account documents."""

DOCUMENTS = (
    "sertifikat_operasi_plastik", "sertifikat_operasi_kecil", "sertifikat_operasi_besar",
    "sertifikat_class_paramedic", "sertifikat_class_co_asst", "file_visum", "file_ktp", "file_kta", "file_skb",
)
DATES = (
    "tanggal_masuk", "tanggal_naik_paramedic", "tanggal_naik_co_asst",
    "tanggal_naik_dokter", "tanggal_naik_dokter_spesialis",
)


def fields(row):
    return {
        **{key: bool(str(row.get(key) or "").strip()) for key in DOCUMENTS},
        **{key: str(row[key])[:10] if row.get(key) else None for key in DATES},
    }


def plan_fields(source, local, baseline=None, snapshot=None):
    source, local = fields(source), fields(local)
    baseline = fields(baseline) if baseline else {}
    previous = snapshot["local_fields"] if snapshot else {}
    projected, captured = {}, {}
    for key, value in source.items():
        if local[key] == value or (key in previous and local[key] == previous[key]) or (
            key not in previous and key in baseline and local[key] == baseline[key]
        ):
            projected[key] = value
            captured[key] = local[key]
    return {"source_fields": projected, "local_fields": captured}
