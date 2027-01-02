#!/usr/bin/env node

import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

import { GLYPHS } from '../extension/core/glyphs.js';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const BANNED_TOKENS = [
    'Shell\\.BlurEffect',
    'Clutter\\.ShaderEffect',
    'GLSLEffect',
    '[vh]fade',
    'add_effect(?:_with_name)?',
    'set_repeat_count',
    'repeat[_-]?count',
    'loop\\s*[:=]\\s*true',
    'repeat\\s*[:=]\\s*(?:-1|Infinity)',
    'set_loop',
    'auto[_-]?reverse',
    'createClock',
    'clockStyle',
    'updateClock',
    'attachUnread',
    'clockX',
    'clockWidth',
    'clockOffsetX',
    'getClock\\w*',
    'di-unread',
    'background-gradient\\w*',
    'linear-gradient',
    'radial-gradient',
    'conic-gradient',
    'box-shadow(?!\\s*:\\s*none\\b)',
    'text-shadow',
    'icon-shadow',
    'drop-shadow',
    'font-family',
    'animation-iteration-count',
    'infinite',
    'animate-pulse',
    'animate-ping',
    'ui/slider\\.js',
];
const BANNED_PATTERN = new RegExp(`\\b(?:${BANNED_TOKENS.join('|')})\\b`, 'gi');
const FONT_STACKS = [
    'SF Pro Display, SF Pro Text, Inter, Adwaita Sans, sans-serif',
    'SF Pro Display, Inter, Adwaita Sans, sans-serif',
];
const DISPLAY_SELECTOR = '.di-hero, .di-clock';
const ICON_HEAD = '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">';
const EMOJI_PATTERN = /[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{FE0F}\u{1F1E6}-\u{1F1FF}\u{2B00}-\u{2BFF}]/gu;

function lineAt(text, index) {
    let line = 1;
    for (let i = 0; i < index && i < text.length; i++) {
        if (text[i] === '\n')
            line++;
    }
    return line;
}

function checkBanned(file, text, violations) {
    BANNED_PATTERN.lastIndex = 0;
    let match = BANNED_PATTERN.exec(text);
    while (match) {
        violations.push(`${file}:${lineAt(text, match.index)}: banned token "${match[0]}"`);
        match = BANNED_PATTERN.exec(text);
    }
    EMOJI_PATTERN.lastIndex = 0;
    let emoji = EMOJI_PATTERN.exec(text);
    while (emoji) {
        violations.push(`${file}:${lineAt(text, emoji.index)}: emoji character in UI source`);
        emoji = EMOJI_PATTERN.exec(text);
    }
}

function skipString(text, state) {
    const quote = text[state.i];
    state.i++;
    while (state.i < text.length) {
        const ch = text[state.i];
        if (ch === '\\') {
            state.i += 2;
            continue;
        }
        if (ch === '\n')
            state.line++;
        state.i++;
        if (ch === quote)
            return;
    }
}

function skipJsBlockComment(text, state) {
    state.i += 2;
    while (state.i < text.length) {
        if (text[state.i] === '*' && text[state.i + 1] === '/') {
            state.i += 2;
            return;
        }
        if (text[state.i] === '\n')
            state.line++;
        state.i++;
    }
}

function skipJsLineComment(text, state) {
    while (state.i < text.length && text[state.i] !== '\n')
        state.i++;
}

function skipJsRegex(text, state) {
    state.i++;
    let inClass = false;
    while (state.i < text.length) {
        const ch = text[state.i];
        if (ch === '\\') {
            state.i += 2;
            continue;
        }
        if (ch === '\n')
            return;
        state.i++;
        if (ch === '[')
            inClass = true;
        else if (ch === ']')
            inClass = false;
        else if (ch === '/' && !inClass) {
            while (state.i < text.length && /[a-zA-Z]/.test(text[state.i]))
                state.i++;
            return;
        }
    }
}

function extractJsStrings(text) {
    const strings = [];
    const len = text.length;
    const regexKeywords = new Set([
        'return', 'typeof', 'instanceof', 'in', 'of', 'new', 'delete', 'void',
        'case', 'do', 'else', 'yield', 'await', 'throw',
    ]);

    const scanTemplate = (state) => {
        state.i++;
        let content = '';
        let startLine = state.line;
        while (state.i < len) {
            const ch = text[state.i];
            if (ch === '\\') {
                content += ch;
                if (text[state.i + 1] !== undefined)
                    content += text[state.i + 1];
                if (text[state.i + 1] === '\n')
                    state.line++;
                state.i += 2;
                continue;
            }
            if (ch === '`') {
                state.i++;
                strings.push({ value: content, line: startLine });
                return;
            }
            if (ch === '$' && text[state.i + 1] === '{') {
                if (content.length > 0)
                    strings.push({ value: content, line: startLine });
                content = '';
                state.i += 2;
                scanCode(state, true);
                startLine = state.line;
                continue;
            }
            if (ch === '\n')
                state.line++;
            content += ch;
            state.i++;
        }
        if (content.length > 0)
            strings.push({ value: content, line: startLine });
    };

    const scanCode = (state, stopAtTemplateBrace) => {
        let depth = 0;
        let canRegex = true;
        while (state.i < len) {
            const ch = text[state.i];
            if (ch === '\n') {
                state.line++;
                state.i++;
                continue;
            }
            if (ch === ' ' || ch === '\t' || ch === '\r') {
                state.i++;
                continue;
            }
            if (ch === '/' && text[state.i + 1] === '/') {
                skipJsLineComment(text, state);
                continue;
            }
            if (ch === '/' && text[state.i + 1] === '*') {
                skipJsBlockComment(text, state);
                continue;
            }
            if (ch === '/' && canRegex) {
                skipJsRegex(text, state);
                canRegex = false;
                continue;
            }
            if (ch === "'" || ch === '"') {
                const quote = ch;
                const startLine = state.line;
                let content = '';
                state.i++;
                while (state.i < len) {
                    const inner = text[state.i];
                    if (inner === '\\') {
                        content += inner;
                        if (text[state.i + 1] !== undefined)
                            content += text[state.i + 1];
                        if (text[state.i + 1] === '\n')
                            state.line++;
                        state.i += 2;
                        continue;
                    }
                    if (inner === '\n')
                        state.line++;
                    state.i++;
                    if (inner === quote)
                        break;
                    content += inner;
                }
                strings.push({ value: content, line: startLine });
                canRegex = false;
                continue;
            }
            if (ch === '`') {
                scanTemplate(state);
                canRegex = false;
                continue;
            }
            if (ch === '{') {
                depth++;
                canRegex = true;
                state.i++;
                continue;
            }
            if (ch === '}') {
                if (stopAtTemplateBrace && depth === 0) {
                    state.i++;
                    return;
                }
                if (depth > 0)
                    depth--;
                canRegex = true;
                state.i++;
                continue;
            }
            if (ch === ')' || ch === ']') {
                canRegex = false;
                state.i++;
                continue;
            }
            if (ch === '(' || ch === '[') {
                canRegex = true;
                state.i++;
                continue;
            }
            if (/[A-Za-z_$]/.test(ch)) {
                let word = '';
                while (state.i < len && /[A-Za-z0-9_$]/.test(text[state.i])) {
                    word += text[state.i];
                    state.i++;
                }
                canRegex = regexKeywords.has(word);
                continue;
            }
            if (ch >= '0' && ch <= '9') {
                while (state.i < len && /[0-9a-zA-Z_.]/.test(text[state.i]))
                    state.i++;
                canRegex = false;
                continue;
            }
            if ((ch === '+' && text[state.i + 1] === '+') || (ch === '-' && text[state.i + 1] === '-')) {
                state.i += 2;
                canRegex = false;
                continue;
            }
            if (ch === '.') {
                canRegex = false;
                state.i++;
                continue;
            }
            canRegex = ch !== '#' && ch !== '?';
            state.i++;
        }
    };

    const state = { i: 0, line: 1 };
    if (text.startsWith('#!')) {
        while (state.i < len && text[state.i] !== '\n')
            state.i++;
    }
    scanCode(state, false);
    return strings;
}

function extractCssDeclarations(text) {
    const declarations = [];
    let i = 0;
    let line = 1;
    const len = text.length;
    let buffer = '';
    let bufferLine = 1;
    let depth = 0;

    const advance = (count = 1) => {
        for (let k = 0; k < count && i < len; k++) {
            if (text[i] === '\n')
                line++;
            i++;
        }
    };

    while (i < len) {
        const ch = text[i];
        if (ch === '\n') {
            line++;
            i++;
            if (buffer.trim().length > 0)
                buffer += '\n';
            continue;
        }
        if (ch === "'" || ch === '"') {
            const quote = ch;
            buffer += ch;
            advance();
            while (i < len) {
                const inner = text[i];
                if (inner === '\\') {
                    buffer += inner;
                    if (text[i + 1] !== undefined)
                        buffer += text[i + 1];
                    if (text[i + 1] === '\n')
                        line++;
                    i += 2;
                    continue;
                }
                buffer += inner;
                if (inner === '\n')
                    line++;
                i++;
                if (inner === quote)
                    break;
            }
            continue;
        }
        if (ch === '/' && text[i + 1] === '*') {
            i += 2;
            while (i < len) {
                if (text[i] === '*' && text[i + 1] === '/') {
                    i += 2;
                    break;
                }
                if (text[i] === '\n')
                    line++;
                i++;
            }
            continue;
        }
        if ((ch === 'u' || ch === 'U') && (i === 0 || !/[A-Za-z0-9_-]/.test(text[i - 1]))
            && text.slice(i, i + 4).toLowerCase() === 'url(') {
            buffer += 'url(';
            advance(4);
            let parens = 1;
            while (i < len && parens > 0) {
                const inner = text[i];
                if (inner === "'" || inner === '"') {
                    const quote = inner;
                    buffer += inner;
                    advance();
                    while (i < len) {
                        const q = text[i];
                        if (q === '\\') {
                            buffer += q;
                            if (text[i + 1] !== undefined)
                                buffer += text[i + 1];
                            i += 2;
                            continue;
                        }
                        buffer += q;
                        if (q === '\n')
                            line++;
                        i++;
                        if (q === quote)
                            break;
                    }
                    continue;
                }
                if (inner === '(')
                    parens++;
                else if (inner === ')')
                    parens--;
                buffer += inner;
                if (inner === '\n')
                    line++;
                i++;
            }
            continue;
        }
        if (ch === '{') {
            depth++;
            buffer = '';
            i++;
            bufferLine = line;
            continue;
        }
        if (ch === '}') {
            if (depth > 0)
                depth--;
            buffer = '';
            i++;
            bufferLine = line;
            continue;
        }
        if (ch === ';') {
            if (depth > 0 && buffer.trim().length > 0) {
                const colon = buffer.indexOf(':');
                if (colon > 0) {
                    const property = buffer.slice(0, colon).trim().toLowerCase();
                    const value = buffer.slice(colon + 1).trim();
                    declarations.push({ property, value, line: bufferLine });
                }
            }
            buffer = '';
            i++;
            bufferLine = line;
            continue;
        }
        if (buffer.trim().length === 0 && ch !== ' ' && ch !== '\t' && ch !== '\r')
            bufferLine = line;
        buffer += ch;
        i++;
    }
    return declarations;
}

const ALLOWED_RADII = new Set([0, 1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28]);
const PX_PATTERN = /-?(?:\d+(?:\.\d+)?|\.\d+)px/g;

function checkFonts(file, text, violations) {
    for (const { index, 1: selector, 2: body } of text.matchAll(/([^{}]+)\{([^}]*)\}/g)) {
        if (/letter-spacing/.test(body) && selector.trim() !== DISPLAY_SELECTOR)
            violations.push(`${file}:${lineAt(text, index)}: letter spacing outside the display figures`);
    }
    return FONT_STACKS.reduce((rest, stack) => rest.replace(`font-family: ${stack};`, ''), text);
}

function checkIcon(file, text, violations) {
    checkBanned(file, text, violations);
    if (!text.startsWith(ICON_HEAD))
        violations.push(`${file}: icon is not drawn on the 24x24 canvas`);
    for (const { index, 0: token } of text.matchAll(/stroke|style=|fill="(?!#ffffff")[^"]*"|<(?!\/|svg |path )\w+/g))
        violations.push(`${file}:${lineAt(text, index)}: "${token}" does not follow the text color in St.Icon`);
}

function checkCss(file, text, violations) {
    checkBanned(file, checkFonts(file, text, violations), violations);
    const declarations = extractCssDeclarations(text);
    for (const declaration of declarations) {
        const property = declaration.property;
        if (property === 'content') {
            if (declaration.value.includes('\u00b7'))
                violations.push(`${file}:${declaration.line}: middle dot separator in CSS content`);
            if (declaration.value.includes(' | '))
                violations.push(`${file}:${declaration.line}: pipe separator in CSS content`);
        }
        const pxValues = declaration.value.match(PX_PATTERN) || [];
        if (/^(padding|margin)(-(top|right|bottom|left|inline|block)(-(start|end))?)?$/.test(property)) {
            for (const token of pxValues) {
                const abs = Math.abs(Number.parseFloat(token));
                if (abs !== 0 && abs % 4 !== 0)
                    violations.push(`${file}:${declaration.line}: ${property} value ${token} is off the 4px grid`);
            }
        }
        if (/^border(-(top|right|bottom|left|inline|block)(-(start|end))?)?(-width)?$/.test(property)) {
            for (const token of pxValues) {
                const abs = Math.abs(Number.parseFloat(token));
                if (abs !== 0 && abs !== 1)
                    violations.push(`${file}:${declaration.line}: ${property} value ${token} is off the 0/1px border width scale`);
            }
        }
        if (/^border(-(top|right|bottom|left)(-(start|end))?)?-radius$/.test(property)) {
            for (const token of pxValues) {
                const abs = Math.abs(Number.parseFloat(token));
                if (!ALLOWED_RADII.has(abs))
                    violations.push(`${file}:${declaration.line}: ${property} value ${token} is off the radius token scale`);
            }
        }
    }
}

function checkShellJs(file, text, violations) {
    checkBanned(file, text, violations);
    const strings = extractJsStrings(text);
    for (const entry of strings) {
        if (entry.value.includes('\u00b7'))
            violations.push(`${file}:${entry.line}: middle dot separator in UI string`);
        if (entry.value.includes(' | '))
            violations.push(`${file}:${entry.line}: pipe separator in UI string`);
    }
    for (const { index, 1: params } of text.matchAll(/new St\.ScrollView\(\{([^}]*)\}/g)) {
        if (!/enable_mouse_scrolling:\s*false/.test(params))
            violations.push(`${file}:${lineAt(text, index)}: scroll view keeps its own mouse scrolling`);
    }
}

function checkBoundary(file, text, violations) {
    const allowed = /^extension\/(?:extension\.js|sources\/session\.js|shell\/home\.js)$/;
    for (const { index, 0: call } of text.matchAll(/createSession|session\.(?:lock|suspend|logout|restart|powerOff|screenshot|openSettings)|activate(?:LockScreen|Suspend|Logout|Restart|PowerOff)/g)) {
        if (!allowed.test(file))
            violations.push(`${file}:${lineAt(text, index)}: system action "${call}" outside the Action Panel`);
    }
}

const violations = [];
let checked = 0;

const extension = join(ROOT, 'extension');
for (const path of readdirSync(extension, { recursive: true }).sort()) {
    if (!/\.(?:css|js)$/.test(path))
        continue;
    const full = join(extension, path);
    const check = path.endsWith('.css') ? checkCss : checkShellJs;
    const file = relative(ROOT, full);
    const text = readFileSync(full, 'utf8');
    check(file, text, violations);
    checkBoundary(file, text, violations);
    checked++;
}

const plasma = join(ROOT, 'plasma', 'package', 'contents');
for (const path of readdirSync(plasma, { recursive: true }).sort()) {
    if (!/\.(?:qml|mjs)$/.test(path))
        continue;
    const full = join(plasma, path);
    const file = relative(ROOT, full);
    const text = readFileSync(full, 'utf8');
    checkShellJs(file, text, violations);
    checked++;
}

const icons = readdirSync(join(extension, 'icons')).sort();
const expected = GLYPHS.map(glyph => `di-${glyph}-symbolic.svg`).sort();
for (const name of new Set([...icons, ...expected])) {
    if (!icons.includes(name) || !expected.includes(name))
        violations.push(`extension/icons/${name}: icon files and GLYPHS disagree`);
}
for (const name of icons) {
    checkIcon(`extension/icons/${name}`, readFileSync(join(extension, 'icons', name), 'utf8'), violations);
    checked++;
}

if (violations.length > 0) {
    for (const violation of violations)
        console.error(violation);
    console.error(`check-unslop: FAIL (${violations.length} violations across ${checked} files)`);
    process.exit(1);
}

console.log(`check-unslop: PASS (${checked} files)`);
