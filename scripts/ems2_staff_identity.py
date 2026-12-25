"""Resolve source staff to local accounts using corroborated identities."""
import collections

from ems2_record_identity import normalized_citizen


def normalized(value):
    return (value or "").strip().casefold()


def medic_links(source_users, local_users):
    def unit(user):
        return normalized(user["unit_code"]) or "roxwood"

    def citizen_key(user):
        citizen = normalized_citizen(user["citizen_id"]).casefold()
        return (citizen, unit(user)) if citizen else None

    source_counts = collections.Counter(citizen_key(user) for user in source_users)
    local_by_id = {int(user["id"]): user for user in local_users}
    local_by_citizen = {}
    for user in local_users:
        if key := citizen_key(user):
            local_by_citizen.setdefault(key, []).append(user)
    links = {}
    for source in source_users:
        source_id = int(source["id"])
        key = citizen_key(source)
        if key and source_counts[key] != 1:
            continue
        matches = local_by_citizen.get(key, []) if key else []
        if matches:
            if len(matches) == 1 and source_counts[key] == 1:
                candidate = local_by_id.get(source_id)
                if (candidate and int(matches[0]["id"]) != source_id
                        and unit(candidate) == unit(source)
                        and corroborates_staff(source, candidate)):
                    continue
                links[source_id] = int(matches[0]["id"])
            continue
        candidate = local_by_id.get(source_id)
        if not candidate or unit(source) != unit(candidate):
            continue
        source_citizen = normalized_citizen(source["citizen_id"]).casefold()
        local_citizen = normalized_citizen(candidate["citizen_id"]).casefold()
        name = normalized(source["full_name"])
        if source_citizen and local_citizen and source_citizen != local_citizen:
            if corroborates_staff(source, candidate):
                links[source_id] = source_id
            continue
        if name and name == normalized(candidate["full_name"]) and not (
            source_citizen and local_citizen and source_citizen != local_citizen
        ):
            links[source_id] = source_id
    target_counts = collections.Counter(links.values())
    return {source: target for source, target in links.items() if target_counts[target] == 1}


def corroborates_staff(source, candidate):
    name = normalized(source["full_name"])
    fields = ("kode_nomor_induk_rs", "tanggal_masuk", "tanggal_lahir_ic", "no_hp_ic")
    return bool(name and name == normalized(candidate["full_name"]) and all(
        normalized_citizen(source.get(field))
        and normalized(source.get(field)) == normalized(candidate.get(field))
        for field in fields
    ))


