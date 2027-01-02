import { glyphFor, GLYPHS } from './glyphs.mjs';
import { PAGES } from './tokens.mjs';

const MONTHS = Object.freeze([
    'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December',
]);
const WEEKDAYS = Object.freeze([
    'Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday',
]);
const WEEKDAYS_SHORT = Object.freeze(['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']);
const GLYPH_SET = new Set(GLYPHS);
const VIDEO_PLAYERS = Object.freeze([
    'vlc', 'mpv', 'celluloid', 'haruna', 'dragon', 'totem', 'showtime', 'kodi', 'smplayer', 'clapper',
]);
const LINK_RE = /^https?:\/\/([^/?#]+)/i;
const BARE_RE = /^((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+)([a-z]{2,63}|xn--[a-z0-9-]{1,59})((?::\d{1,5})?(?:[/?#]\S*)?)$/i;
const SEARCH_URL = 'https://www.google.com/search?q=';
const DESKTOP_RE = /([^/]+)\.desktop$/i;

const ICON_ALIASES = Object.freeze({
    night: 'night-light',
    dark: 'dark-style',
    'power-balanced': 'power-mode',
    'power-performance': 'power-mode',
    'power-saver': 'power-mode',
    'bluetooth-off': 'bluetooth',
    'battery-100': 'battery-full',
    'battery-75': 'battery',
    'battery-50': 'battery-half',
    'battery-25': 'battery-low',
    'battery-0': 'battery-low',
});

export function glyphName(source, fallback = 'bell') {
    const key = String(source || '');
    const resolved = glyphFor(key);
    if (resolved)
        return resolved;
    if (ICON_ALIASES[key])
        return ICON_ALIASES[key];
    return GLYPH_SET.has(fallback) ? fallback : 'bell';
}

export function overlayKind(face) {
    const tag = face ? face.tag : 'idle';
    if (PAGES.includes(tag))
        return 'card';
    return tag === 'notice' || tag === 'elapsed' ? 'banner' : '';
}

export function routeFace(shown, face) {
    const kind = overlayKind(face);
    return {
        pill: kind === '' ? face : shown.pill,
        card: kind === 'card' ? face : shown.card,
    };
}

export function bannerLingers(previousKind, nextKind) {
    return previousKind === 'banner' && nextKind === '';
}

export function relaysMedia(shownMedia, media) {
    return Boolean(media || shownMedia);
}

export function overlayAnchorPoint(edge, body) {
    const middleX = body.x + (body.width - 1) / 2;
    const middleY = body.y + (body.height - 1) / 2;
    if (edge === 'bottom')
        return { x: middleX, y: body.y + body.height };
    if (edge === 'left')
        return { x: body.x - 1, y: middleY };
    if (edge === 'right')
        return { x: body.x + body.width, y: middleY };
    return { x: middleX, y: body.y };
}

export function overlayPlacement(edge, stage, item) {
    const centerX = (stage.width - item.width) / 2;
    const centerY = (stage.height - item.height) / 2;
    if (edge === 'bottom')
        return { x: centerX, y: stage.height - item.height };
    if (edge === 'left')
        return { x: 0, y: centerY };
    if (edge === 'right')
        return { x: stage.width - item.width, y: centerY };
    return { x: centerX, y: 0 };
}

export function readNotice(model, roles) {
    const index = model.index(0, 0);
    const title = String(model.data(index, roles.summary) || '');
    const body = String(model.data(index, roles.body) || '');
    if (!title && !body)
        return null;
    return { app: String(model.data(index, roles.app) || 'Notification'), title, body };
}

export function glyphUrl(source, fallback = 'bell') {
    return `../icons/di-${glyphName(source, fallback)}-symbolic.svg`;
}

export function parseJsonArray(raw) {
    if (Array.isArray(raw))
        return raw;
    if (typeof raw !== 'string' || raw.trim() === '')
        return [];
    try {
        const parsed = JSON.parse(raw);
        return Array.isArray(parsed) ? parsed : [];
    } catch (_error) {
        return [];
    }
}

export function formatTimeParts(timestampMs, use24h) {
    const date = new Date(timestampMs);
    const hours = date.getHours();
    const minutes = String(date.getMinutes()).padStart(2, '0');
    const dayName = WEEKDAYS[date.getDay()];
    const monthName = MONTHS[date.getMonth()];
    const dateLabel = `${dayName}, ${monthName} ${date.getDate()}`;
    if (use24h) {
        return {
            time: `${String(hours).padStart(2, '0')}:${minutes}`,
            period: '',
            date: dateLabel,
        };
    }
    const twelve = hours % 12 === 0 ? 12 : hours % 12;
    return {
        time: `${twelve}:${minutes}`,
        period: hours < 12 ? 'AM' : 'PM',
        date: dateLabel,
    };
}

export function formatMonthHeading(year, month) {
    return `${MONTHS[((month % 12) + 12) % 12]} ${year}`;
}

export function weekdayHeaders(weekStart) {
    const start = weekStart ? 1 : 0;
    return Array.from({ length: 7 }, (_item, index) => WEEKDAYS_SHORT[(start + index) % 7]);
}

export function isVideoPlayer(identity, desktopId) {
    const combined = `${identity || ''} ${desktopId || ''}`.toLowerCase();
    return VIDEO_PLAYERS.some(name => combined.includes(name));
}

export function desktopIdFromUrl(rawUrl) {
    const text = String(rawUrl || '').trim();
    if (!text.endsWith('.desktop'))
        return null;
    const match = text.match(DESKTOP_RE);
    return match ? `${match[1]}.desktop` : null;
}

export function classifyDrop(urls, text) {
    const list = Array.isArray(urls) ? urls.map(item => String(item || '').trim()).filter(Boolean) : [];
    for (const url of list) {
        const appId = desktopIdFromUrl(url);
        if (appId)
            return { kind: 'app', id: appId };
    }
    for (const url of list) {
        const link = url.match(LINK_RE);
        if (link)
            return { kind: 'web', action: 'open', uri: url, label: link[1].toLowerCase() };
    }
    const clean = String(text || '').replace(/\s+/g, ' ').trim();
    if (!clean)
        return null;
    const link = clean.match(LINK_RE);
    if (link)
        return { kind: 'web', action: 'open', uri: clean, label: link[1].toLowerCase() };
    const bare = clean.match(BARE_RE);
    if (bare) {
        const uri = `https://${clean}`;
        return { kind: 'web', action: 'open', uri, label: clean.split('/')[0].toLowerCase() };
    }
    if (/^[a-z][a-z0-9+.-]*:/i.test(clean) || clean.startsWith('/'))
        return null;
    const query = clean.slice(0, 256);
    return { kind: 'web', action: 'search', uri: `${SEARCH_URL}${encodeURIComponent(query)}`, label: query };
}

export function appDisplayName(desktopId) {
    const base = String(desktopId || '').replace(/\.desktop$/i, '');
    const parts = base.split('.');
    const tail = parts[parts.length - 1] || base;
    return tail.replace(/[-_]+/g, ' ').replace(/\b\w/g, ch => ch.toUpperCase());
}

export function batteryGlyph(percent, charging) {
    if (charging)
        return 'battery-charging';
    if (percent >= 88)
        return 'battery-full';
    if (percent >= 63)
        return 'battery';
    if (percent >= 38)
        return 'battery-half';
    return 'battery-low';
}
