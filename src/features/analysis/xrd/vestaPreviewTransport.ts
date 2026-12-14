import { resourceHash } from '../../../platform/storedZip';
import { wireStructureInspectRequest, type StructureInspectRequest } from './structureInspectTransport';

type Change = { line: number; operation_index: number; source: string; target: string; replacements: number };
export type VestaPreviewReport = {
    version: 1;
    method: 'vesta-half-translation-v1';
    source_sha256: string;
    normalized_sha256: string;
    normalized_cif: string;
    operation_sha256: string;
    operation_tag: string;
    operation_count: number;
    replacement_count: number;
    changes: Change[];
};

const tag = '_space_group_symop_operation_xyz';
const encoder = new TextEncoder();
const object = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
function check(ok: unknown): asserts ok {
    if (!ok) throw new Error('XRD_VESTA_RESULT');
}

export function hasVestaHeader(source: string) {
    for (const raw of source.split(/\r?\n/)) {
        const line = raw.replace(/^[ \t]+/, '');
        if (line && !line.startsWith('#')) return /^data_VESTA_[^ \t\r\n\f]/.test(line);
    }
    return false;
}

export function wireVestaPreviewRequest(input: StructureInspectRequest) {
    const { request } = wireStructureInspectRequest(input);
    if (!hasVestaHeader(request.cif)) throw new Error('XRD_VESTA_SOURCE');
    return { action: 'preview-vesta-operations-v1' as const, request };
}

// v1 only permits diagonal ±1 and 0 or ½ translations. Sorting their six bits
// (negative, then translated) matches the native lexicographic unsigned keys.
function operationHash(keys: string[]) {
    const prefix = encoder.encode('APIO-EXPLICIT-SYMMETRY-1\0');
    const bytes = new Uint8Array(prefix.length + 96 * keys.length);
    bytes.set(prefix);
    const view = new DataView(bytes.buffer);
    for (const [i, key] of keys.sort().entries()) {
        const start = prefix.length + i * 96;
        for (let axis = 0; axis < 3; axis++) {
            view.setBigInt64(start + 32 * axis, key[axis] === '1' ? -1n : 1n, true);
            view.setFloat64(start + 72 + 8 * axis, key[axis + 3] === '1' ? .5 : 0, true);
        }
    }
    return resourceHash(bytes);
}

// Replay only the narrow, single-quoted operation loop. Under no circumstances
// is this proof used to offer a client-side repair if the worker refused.
function replay(source: string, changes: unknown[]) {
    const lines = source.split('\n'), keys: string[] = [];
    let afterLoop = false, inRows = false, edits = 0, total = 0;
    for (const [i, raw] of lines.entries()) {
        const line = i < lines.length - 1 && raw.endsWith('\r') ? raw.slice(0, -1) : raw;
        const body = line.replace(/^[ \t]+/, '');
        check(!line.includes('\r') && !line.startsWith(';') && !body.startsWith('#\\#CIF_2.0'));
        if (!body || body.startsWith('#')) continue;
        const first = body.split(/[ \t\f]/, 1)[0].toLowerCase();
        check(!first.startsWith('save_') && first !== 'global_');
        if (first === tag && body.slice(tag.length).trim() === '') {
            check(afterLoop && !inRows && keys.length === 0);
            inRows = true;
        } else if (first.startsWith('_') || first.startsWith('data_') || first === 'loop_' || first === 'stop_') {
            inRows = false;
        } else if (inRows) {
            const row = /^'([^']{1,96})'(?:[ \t]+(?:#[^\n]*)?)?$/.exec(body);
            check(row && keys.length < 192);
            const op = row[1];
            check(/^ *-?x(?:\+1\/2t?)? *, *-?y(?:\+1\/2t?)? *, *-?z(?:\+1\/2t?)? *$/.test(op));
            const terms = op.split(',').map(term => term.trim());
            const replacements = terms.filter(term => term.endsWith('t')).length;
            if (replacements) {
                const target = op.replaceAll('+1/2t', '+1/2'), change = changes[edits++];
                check(object(change) && change.line === i + 1 && change.operation_index === keys.length &&
                    change.source === op && change.target === target && change.replacements === replacements);
                const start = line.length - body.length + 1;
                lines[i] = raw.slice(0, start) + target + raw.slice(start + op.length);
                total += replacements;
            }
            keys.push(terms.map(t => Number(t.startsWith('-'))).join('') + terms.map(t => Number(t.includes('+'))).join(''));
        }
        afterLoop = /^loop_[ \t]*$/i.test(body);
    }
    check(edits === changes.length && new Set(keys).size === keys.length);
    return { copy: lines.join('\n'), total, keys };
}

export async function readVestaPreviewReport(value: unknown, source: string): Promise<VestaPreviewReport> {
    check(source.length <= 131072 && encoder.encode(source).length <= 131072 && hasVestaHeader(source));
    check(object(value) && value.version === 1 && value.method === 'vesta-half-translation-v1' &&
        value.operation_tag === tag && Array.isArray(value.changes) && value.changes.length > 0 && value.changes.length <= 192);
    const { copy, total, keys } = replay(source, value.changes);
    check(value.normalized_cif === copy && value.replacement_count === total && value.operation_count === keys.length);
    const [original, normalized, operations] = await Promise.all([
        resourceHash(encoder.encode(source)), resourceHash(encoder.encode(copy)), operationHash(keys),
    ]);
    check(value.source_sha256 === original && value.normalized_sha256 === normalized && value.operation_sha256 === operations);
    return value as VestaPreviewReport;
}
