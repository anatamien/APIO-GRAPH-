import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import {
    hasVestaHeader, readVestaPreviewReport, wireVestaPreviewRequest, type VestaPreviewReport,
} from '../../src/features/analysis/xrd/vestaPreviewTransport';

const sha = (s: string) => createHash('sha256').update(s).digest('hex');
const tag = '_space_group_symop_operation_xyz';
const changed = [
    { line: 9, operation_index: 2, source: '-x, y+1/2t, -z+1/2t', target: '-x, y+1/2, -z+1/2', replacements: 2 },
    { line: 10, operation_index: 3, source: 'x, -y+1/2t, z+1/2t', target: 'x, -y+1/2, z+1/2', replacements: 2 },
];
function fixture(eol = '\r\n') {
    // Deliberately include identical tokens outside the symmetry data block and no terminal newline.
    const source = ['# проверка', 'data_VESTA_demo', "_name 'x+1/2t, y, z'", 'loop_', tag, "'x, y, z'", "'-x, -y, -z'",
        '# x+1/2t, y, z', "   '-x, y+1/2t, -z+1/2t'", "\t'x, -y+1/2t, z+1/2t'  # 1/2t", 'loop_', '_note',
        "'-x, y+1/2t, -z+1/2t'"].join(eol);
    const normalized = changed.reduce((s, row) => s.replace(row.source, row.target), source);
    const result: VestaPreviewReport = {
        version: 1, method: 'vesta-half-translation-v1', source_sha256: sha(source),
        normalized_sha256: sha(normalized), normalized_cif: normalized, operation_count: 4, operation_tag: tag,
        operation_sha256: '6307658604c360d6f2c7f5c2379571d2e834c8f37564427811d2e718649e2447',
        replacement_count: 4, changes: structuredClone(changed),
    };
    return { source, result };
}

describe('explicit VESTA operation preview', () => {
    it('sends one exact labelled source, not a phase or an inferred filename', () => {
        const { source } = fixture();
        expect(wireVestaPreviewRequest({ version: 1, cif: source })).toEqual({
            action: 'preview-vesta-operations-v1', request: { version: 1, cif: source },
        });
        expect(hasVestaHeader('\n  # sample\r\n  data_VESTA_a  # header\n')).toBe(true);
        for (const text of ['data_VESTA_\n', '# data_VESTA_x\n', 'data_other\ndata_VESTA_x\n', 'data_vesta_x\n']) {
            expect(hasVestaHeader(text)).toBe(false);
            expect(() => wireVestaPreviewRequest({ version: 1, cif: text })).toThrow();
        }
        expect(() => wireVestaPreviewRequest({ version: 1, cif: source + 'Ж'.repeat(65536) })).toThrow();
    });

    it.each(['\r\n', '\n'])('proves only operation rows changed, including the original %j separators', async eol => {
        const { source, result } = fixture(eol);
        await expect(readVestaPreviewReport(result, source)).resolves.toEqual(result);
    });

    it('rejects forged metadata and change records, even with correct file hashes', async () => {
        const { source, result } = fixture();
        for (const patch of [
            { version: 2 }, { method: 'other' }, { operation_tag: '_note' }, { operation_count: 5 }, { replacement_count: 2 },
            { source_sha256: result.normalized_sha256 }, { normalized_sha256: result.source_sha256 },
            { operation_sha256: 'b'.repeat(64) }, { changes: [] }, { changes: [...changed].reverse() },
            { changes: [changed[0], changed[0]] }, { changes: [undefined, changed[1]] },
            ...[{ line: 13 }, { line: 9.5 }, { operation_index: 3 }, { source: 'x' }, { target: 'x' }, { replacements: 1 }]
                .map(p => ({ changes: [{ ...changed[0], ...p }, changed[1]] })),
        ]) {
            await expect(readVestaPreviewReport({ ...result, ...patch }, source)).rejects.toThrow('XRD_VESTA_RESULT');
        }
    });

    it('rejects even rehashed nonoperation edits, newline changes and malformed suffixes', async () => {
        const { source, result } = fixture();
        const text = result.normalized_cif;
        for (const copy of [text + '\r\n', text.replaceAll('\r', ''), text.replace('проверка', 'другой'),
            text.replace('# 1/2t', '# 1/2'), text.replaceAll('+1/2t', '+1/2'), text.replace('x, y, z', 'z, y, x')]) {
            await expect(readVestaPreviewReport({ ...result, normalized_cif: copy, normalized_sha256: sha(copy) }, source))
                .rejects.toThrow('XRD_VESTA_RESULT');
        }
        for (const bad of [source.replace('y+1/2t', 'y+11/2t'), source.replace('loop_', ';loop_'),
            source.replace(tag, '_note'), source.replace('data_VESTA_demo', 'data_other')]) {
            await expect(readVestaPreviewReport({ ...result, source_sha256: sha(bad) }, bad)).rejects.toThrow('XRD_VESTA_RESULT');
        }
    });
});
