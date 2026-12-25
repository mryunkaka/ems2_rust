"""Compare snapshot identity without accepting a changed Citizen ID."""

def normalized_citizen(value):
    text = str(value or "").strip()
    return "" if text in ("", "-", "—") else text


def identity_status(snapshot, code, patient):
    cells = snapshot.get("data", {}).get("cells", [])
    if len(cells) < 5 or len(patient) < 2 or snapshot["record_code"] != code:
        return "conflict"
    old_name, old_citizen = cells[2], cells[4]
    name, citizen = patient[:2]
    if old_name == name and old_citizen == citizen:
        return "same"
    if (snapshot["record_code"] and old_name == name
            and str(name or "").strip() not in ("", "-", "—")
            and not normalized_citizen(old_citizen) and not normalized_citizen(citizen)):
        return "same"
    if (old_citizen == citizen and str(citizen or "").strip() not in ("", "-", "—")
            and str(old_name or "").strip() not in ("", "-", "—")
            and str(name or "").strip() not in ("", "-", "—")):
        return "name_corrected"
    return "conflict"


def corrected_name(data, name):
    updated = dict(data)
    cells = list(data["cells"])
    old_name = cells[2]
    cells[2] = name
    updated["cells"] = cells
    info = list(data.get("info", []))
    if info and len(info[0]) == 2 and info[0][1] == old_name:
        info[0] = [info[0][0], name]
        updated["info"] = info
    return updated
