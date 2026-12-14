import type { XrdCif } from '../types';
import type { RmrslnRecord } from './types';

const keys = ['length_a', 'length_b', 'length_c', 'angle_alpha', 'angle_beta', 'angle_gamma', 'volume'] as const;
const dimensions = ['A', 'B', 'C', 'Alpha', 'Beta', 'Gamma'];
const number = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;
const cifNumber = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?(?:\(\d+\))?$/;
const tag = /^([ \t]*_cell_(length_[abc]|angle_(?:alpha|beta|gamma)|volume)[ \t]+)(\S+)([ \t]*(?:#.*)?)$/i;
const marker = '# APIO_RIGAKU_CELL_V1 ';
const basename = (value: string) => value.trim().replace(/\.cif$/i, '').toLowerCase();
const symbol = (value: string) => value.replace(/\s+/g, '').toLowerCase();
type Values = Partial<Record<typeof keys[number], string>>;
type Snapshot = { archive: string; branch: string; phase: number; original: Values };

function cellVolume(values: number[]) {
    const [a, b, c, alpha, beta, gamma] = values;
    if ([a, b, c].some(x => !(x > 0 && x <= 1e4)) || [alpha, beta, gamma].some(x => !(x > 0 && x < 180))) return 0;
    const [u, v, w] = [alpha, beta, gamma].map(x => Math.cos(x * Math.PI / 180));
    const determinant = 1 - u*u - v*v - w*w + 2*u*v*w;
    return determinant > 1e-12 ? a*b*c*Math.sqrt(determinant) : 0;
}

/** Deliberately recognize a simple, single-block CIF subset. Do not edit
 * token streams with multiline text, save frames, tables of cell values, or
 * alternate settings inferred from number alone. The Rust worker remains the
 * authority for CIF validity before calculating. */
function inspectCif(text: string) {
    const lines = text.replace(/^\uFEFF/, '').split(/\r\n|\n|\r/);
    if (lines.some(l => /^;|^[ \t]*(?:save_.+|global_)(?:\s|$)/i.test(l))) return;
    const blocks = lines.map(l => /^[ \t]*(data_[^\s#]+)[ \t]*(?:#.*)?$/i.exec(l)).filter(m => !!m);
    if (blocks.length !== 1) return;
    const start = lines.findIndex(l => /^[ \t]*data_/i.test(l));
    const firstLoop = lines.findIndex(l => /^[ \t]*loop_(?:\s|$)/i.test(l));
    const limit = firstLoop < 0 ? lines.length : firstLoop;
    const scalar = (pattern: RegExp) => {
        const matches = lines.flatMap((l, i) => pattern.test(l) ? [{ l, i }] : []);
        if (!matches.length) return undefined;
        if (matches.length !== 1 || matches[0].i <= start || matches[0].i >= limit) return '';
        const value = /^[ \t]*\S+[ \t]+(?:'([^']+)'|"([^"]+)"|([^\s#]+))[ \t]*(?:#.*)?$/.exec(matches[0].l);
        return value ? value[1] ?? value[2] ?? value[3] : '';
    };
    const hm = [
        scalar(/^[ \t]*_space_group_name_h-m_alt(?:\s|$)/i),
        scalar(/^[ \t]*_symmetry_space_group_name_h-m(?:\s|$)/i),
    ].filter(x => x !== undefined).map(symbol);
    const group = [
        scalar(/^[ \t]*_space_group_it_number(?:\s|$)/i),
        scalar(/^[ \t]*_symmetry_int_tables_number(?:\s|$)/i),
    ].filter(x => x !== undefined);
    if (!hm.length || !hm[0] || hm.some(x => x !== hm[0])
        || !group.length || !/^[1-9]\d{0,2}$/.test(group[0]) || group.some(x => x !== group[0])) return;

    const original: Values = {};
    for (const [i, line] of lines.entries()) {
        if (!/^[ \t]*_cell_(?:length_[abc]|angle_(?:alpha|beta|gamma)|volume)(?:\s|$)/i.test(line)) continue;
        const m = tag.exec(line);
        if (!m || i <= start || i >= limit || !cifNumber.test(m[3])) return;
        const k = m[2].toLowerCase() as keyof Values;
        if (original[k] !== undefined) return;
        original[k] = m[3];
    }
    if (!keys.slice(0, 6).every(k => original[k] !== undefined)) return;
    return { block: blocks[0][1].toLowerCase(), hm: hm[0], group: group[0], original };
}

function withValues(text: string, values: Values) {
    return text.split(/(\r\n|\n|\r)/).map(line => line.replace(tag, (whole, pre: string, key: string, _value: string, tail: string) => {
        const value = values[key.toLowerCase() as keyof Values];
        return value === undefined ? whole : pre + value + tail;
    })).join('');
}

function decode(text: string): { snapshot: Snapshot; original: string } | undefined {
    const clean = text.replace(/^\uFEFF/, '');
    if (!clean.startsWith(marker)) return;
    const end = clean.indexOf('\n');
    if (end < 0 || end > 2048) return;
    try {
        const value: Snapshot = JSON.parse(clean.slice(marker.length, end).trimEnd());
        if (!value || !/^[a-f0-9]{64}$/.test(value.archive) || typeof value.branch !== 'string'
            || !Number.isInteger(value.phase) || !value.original || Array.isArray(value.original)
            || Object.entries(value.original).some(([k, v]) => !keys.includes(k as keyof Values) || typeof v !== 'string' || !cifNumber.test(v))) return;
        const body = clean.slice(end + 1);
        const info = inspectCif(body);
        if (!info || Object.keys(info.original).some(k => !Object.hasOwn(value.original, k))
            || Object.keys(value.original).length !== Object.keys(info.original).length) return;
        return { snapshot: value, original: (text.startsWith('\uFEFF') ? '\uFEFF' : '') + withValues(body, value.original) };
    } catch { return; }
}

export function isRmrsRefinedCell(text: string) {
    return text.replace(/^\uFEFF/, '').startsWith(marker);
}

export function withoutRmrsCells(phases: XrdCif[]): XrdCif[] {
    return phases.flatMap(phase => {
        if (!isRmrsRefinedCell(phase.text)) return [phase];
        const decoded = decode(phase.text);
        return decoded ? [{ ...phase, text: decoded.original }] : [];
    });
}

export function rmrsCellOption(record: RmrslnRecord, phase: XrdCif) {
    const { settings, curveDatasetIds } = record;
    if (!['WPPF/Profile', 'WPPF/Background'].every(path => curveDatasetIds.some(c => c.path === path))
        || Object.keys(settings).some(k => /^PDSample(?:#|\/PhaseArray\[[1-9])/.test(k))) return;
    const selected = isRmrsRefinedCell(phase.text);
    const decoded = selected ? decode(phase.text) : undefined;
    if (selected && !decoded) return;
    const original = { ...phase, text: decoded?.original ?? phase.text };
    const cif = inspectCif(original.text);
    if (!cif) return;

    const candidates = curveDatasetIds.flatMap(({ path }) => {
        const match = /^PDSample\/Phase\[(\d+)\]\/WPFProfile$/.exec(path);
        if (!match) return [];
        const index = Number(match[1]);
        const root = 'PDSample/PhaseArray[0]/Phase[' + index + ']/';
        const compound = root + 'Compound[0]/';
        const cell = compound + 'Cell[0]/';
        const meta = root + 'PhaseIDInfo[0]/';
        if (Object.keys(settings).some(k => k.startsWith(root) && /^(?:Compound|PhaseIDInfo)\[[1-9]|^Compound\[0\]\/Cell\[[1-9]|^Compound\[0\]\/Cell\[0\]\/(?:A|B|C|Alpha|Beta|Gamma)\[[1-9]|^Compound\[0\]\/Cell\[0\]\/(?:A|B|C|Alpha|Beta|Gamma)\[0\]\/Value\[[1-9]/.test(k.slice(root.length)))) return [];
        const name = settings[meta + 'CSDName[0]'];
        if (!name || !/^[^/\\]+\.cif$/i.test(name)
            || settings[meta + 'Source[0]'] !== 'SRC_CIF_IMPORT' || basename(name) !== basename(phase.name)
            || settings[meta + 'CSDCardNo[0]']?.toLowerCase() !== cif.block
            || settings[compound + 'SpaceGroupNo[0]'] !== cif.group
            || symbol(settings[compound + 'SpaceGroupSymbol[0]'] ?? '') !== cif.hm) return [];
        const raw = dimensions.map(k => settings[cell + k + '[0]/Value[0]']);
        if (!raw.every(v => !!v && number.test(v))) return [];
        const v = cellVolume(raw.map(Number));
        if (!v) return [];
        const replacements = Object.fromEntries(keys.slice(0, 6).map((k, i) => [k, raw[i]])) as Values;
        if (cif.original.volume !== undefined) replacements.volume = String(v);
        return [{ index, replacements }];
    });
    if (candidates.length !== 1) return;
    const { index, replacements } = candidates[0];
    const snapshot: Snapshot = { archive: record.archiveSHA256, branch: record.branchId, phase: index, original: cif.original };
    const bom = original.text.startsWith('\uFEFF') ? '\uFEFF' : '';
    const rendered = bom + marker + JSON.stringify(snapshot) + '\n' + withValues(original.text.slice(bom.length), replacements);
    if (new TextEncoder().encode(rendered).length > 1024 * 1024 || selected && phase.text !== rendered) return;
    return { selected: selected ? 'refined' as const : 'original' as const, original, refined: { ...phase, text: rendered }, archived: keys.slice(0, 6).map(k => replacements[k]!) };
}
