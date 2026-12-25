export function csrfHeaders(): Record<string, string> {
    const token = document.cookie.split('; ').find(cookie => cookie.startsWith('XSRF-TOKEN='))?.slice('XSRF-TOKEN='.length);
    if (!token) return {};
    try {
        return { 'X-XSRF-TOKEN': decodeURIComponent(token) };
    } catch {
        return {};
    }
}
