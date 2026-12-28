export function needsIdChoice(buyers: { citizen_id: string }[], id: string) {
    return buyers.some(buyer => buyer.citizen_id === id) &&
        buyers.some(buyer => buyer.citizen_id.length > id.length && buyer.citizen_id.startsWith(id));
}
