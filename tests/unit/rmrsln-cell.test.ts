import { describe, expect, it } from 'vitest';
import { rmrsCellOption } from '../../src/features/analysis/xrd/rmrsln/cell';
import type { RmrslnRecord } from '../../src/features/analysis/xrd/rmrsln/types';

const prefix = 'PDSample/PhaseArray[0]/Phase[0]/';
const values = ['14.275054852292424', '26.221884818453404', '5.722965999463737', '90', '90', '90'];
const record = {
    version: 1, archiveSHA256: 'a'.repeat(64), branchId: '0/1/7',
    curveDatasetIds: ['WPPF/Profile', 'WPPF/Background', 'PDSample/Phase[0]/WPFProfile'].map(path => ({ id: path, path })),
    settings: Object.fromEntries([
        ['Compound[0]/SpaceGroupNo[0]', '52'], ['Compound[0]/SpaceGroupSymbol[0]', 'Pncn'],
        ['PhaseIDInfo[0]/CSDCardNo[0]', 'data_Test'], ['PhaseIDInfo[0]/CSDName[0]', 'Reference.cif'],
        ['PhaseIDInfo[0]/Source[0]', 'SRC_CIF_IMPORT'],
        ...['A', 'B', 'C', 'Alpha', 'Beta', 'Gamma'].map((key, i) => [`Compound[0]/Cell[0]/${key}[0]/Value[0]`, values[i]]),
    ].map(([key, value]) => [prefix + key, value])),
} as RmrslnRecord;
const text = [
    'data_Test', "_space_group_name_H-M_alt 'P n c n'", '_space_group_IT_number 52',
    '_cell_length_a 13.4(2) # annotation', '_cell_length_b 26.79999', '_cell_length_c 5.28',
    '_cell_angle_alpha 90', '_cell_angle_beta 90', '_cell_angle_gamma 90', '_cell_volume 1896.152893',
    'loop_', '_space_group_symop_operation_xyz', "'x, y, z'", '',
].join('\r\n');
const phase = { id: 'phase', name: 'Reference', text };

describe('reviewing the archived refined cell', () => {
    it('matches a CIF phase and switches exactly and reversibly in memory', () => {
        const option = rmrsCellOption(record, phase)!;
        expect(option.selected).toBe('original');
        expect(option.refined.text).toContain('_cell_length_a 14.275054852292424 # annotation');
        expect(option.refined.text).not.toContain('_cell_volume 1896.152893');
        expect(phase.text).toBe(text);
        const reopened = rmrsCellOption(record, option.refined)!;
        expect(reopened.selected).toBe('refined');
        expect(reopened.original).toEqual(phase);
        expect(rmrsCellOption({...record, branchId:'0/2'}, option.refined)).toBeUndefined();
        expect(rmrsCellOption(record, {...option.refined, text:option.refined.text.replace('14.275054852292424 #', '14.4 #')})).toBeUndefined();
    });

    it('refuses other files, blocks, settings, ambiguous data and invalid archive cells', () => {
        for (const candidate of [
            {...phase, name:'Other'},
            {...phase, text:text.replace('data_Test', 'data_Other')},
            {...phase, text:text.replace('P n c n', 'P n n a')},
            {...phase, text:text + 'data_another\n'},
            {...phase, text:text + '_cell_length_a 14\n'},
            {...phase, text:text.replace('_cell_length_c 5.28', '_cell_length_c ?')},
        ]) expect(rmrsCellOption(record, candidate)).toBeUndefined();
        expect(rmrsCellOption({...record, curveDatasetIds:[]}, phase)).toBeUndefined();
        const key = prefix + 'Compound[0]/Cell[0]/A[0]/Value[0]';
        for(const v of ['NaN', '0', '14.2;skip']) expect(rmrsCellOption({...record, settings:{...record.settings,[key]:v}}, phase)).toBeUndefined();
        expect(rmrsCellOption({...record, settings:{...record.settings,[key.replace('/Cell[0]/','/Cell[1]/')]: '15'}}, phase)).toBeUndefined();
    });
});
