"""Normalize account leave state and map source reviewer references."""
from datetime import datetime

FIELDS = ("cuti_start_date", "cuti_end_date", "cuti_days_total", "cuti_original_days", "cuti_status",
          "cuti_approved_by", "cuti_approved_at", "cuti_ended_at", "cuti_ended_by")
REFERENCES = {"cuti_approved_by", "cuti_ended_by"}
NUMBERS = REFERENCES | {"cuti_days_total", "cuti_original_days"}


def leave_state(row, links=None):
    result = {}
    for field in FIELDS:
        value = row.get(field)
        if value is not None and field in REFERENCES and links is not None:
            if int(value) not in links:
                return None
            value = links[int(value)]
        if value is not None and field in NUMBERS:
            value = int(value)
        if value is not None and field.endswith("_at"):
            value = datetime.fromisoformat(str(value)).replace(tzinfo=None).isoformat(sep=" ")
        result[field] = value
    return result
