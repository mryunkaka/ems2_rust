"""Normalize employment fields and map source account references."""
from datetime import datetime

FIELDS = ("is_active", "resigned_at", "resigned_by", "resign_reason",
          "reactivated_at", "reactivated_by", "reactivated_note")
REFERENCES = {"resigned_by", "reactivated_by"}


def employment(row, links=None):
    result = {}
    for field in FIELDS:
        value = row.get(field)
        if value is not None and field in REFERENCES:
            if links is not None:
                if int(value) not in links:
                    return None
                value = links[int(value)]
            value = int(value)
        if value is not None and field.endswith("_at"):
            value = datetime.fromisoformat(str(value)).replace(tzinfo=None).isoformat(sep=" ")
        if field == "is_active":
            if value is None or str(value) not in ("0", "1"):
                return None
            value = int(value)
        result[field] = value
    return result
