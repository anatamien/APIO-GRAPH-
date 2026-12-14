import { describe, expect, it } from 'vitest';
import { createProject } from '../../src/domain/model';
import { deserialize, serialize } from '../../src/domain/project';
import { importRmrsln, rmrslnRecord } from '../../src/features/analysis/xrd/rmrsln/operations';
import { planRmrslnRecipe } from '../../src/features/analysis/xrd/rmrsln/recipe';
import { rmrslnFixture } from '../fixtures/rmrsln';

const scan = 'MeasuredProfile/DataHeader/ScanInformation/';
const generator = 'MeasuredProfile/DataHeader/XrayGenerator/';
const mono = { source: 'RMRSln header Ka1', wavelengths_a: [1.540593], relative_intensity: [1] };

function branch() {
    const f = rmrslnFixture(), m = f.selected!.measurement;
    m.radiation = structuredClone(mono);
    m.x[1] = 10.02; // Deliberately non-uniform; never rebuild from header fields.
    Object.assign(f.selected!.settings, {
        [scan + 'AxisName[0]']: 'TwoThetaTheta',
        [scan + 'PositionUnit[0]']: 'deg',
        [scan + 'IntensityUnit[0]']: 'counts',
        [scan + 'DataCount[0]']: '999',
        [generator + 'WaveType[0]']: 'Ka1',
        [generator + 'WavelengthKalpha1[0]']: '1.540593',
        'WPPF/UseRange[0]': 'true',
        'WPPF/Background[0]/Type[0]': 'BSPLINE',
        'PDInstrumentModel/ScanRange[0]/Stop[0]': '90',
    });
    const { project, sourceId } = importRmrsln(createProject(), f, 'Synthetic.rmrsln');
    const record = rmrslnRecord(project, sourceId)!;
    return { project, sourceId, record, source: project.datasets[0], plan: () => planRmrslnRecipe(project, record) };
}

describe('RMRSln measurement to APIO draft', () => {
    it('proposes only actual measured limits, documented mono wavelength and stored sigma, even after APH reopen', () => {
        const { project, sourceId, plan } = branch(), before = structuredClone(project);
        const expected = {
            status: 'ready', sourceId, weightMode: 'uncertainty', issues: [],
            settings: { min_angle: 10, max_angle: 13.9, wavelength: 1.540593 },
        };
        expect(plan()).toEqual(expected);
        expect(project).toEqual(before);
        expect(project.calculations).toHaveLength(0);
        const reopened = deserialize(serialize(project)).project;
        expect(planRmrslnRecipe(reopened, rmrslnRecord(reopened, sourceId)!)).toEqual(expected);
    });

    it('requires review for degrees with missing axis and missing radiation, never guessing from project axes', () => {
        const { project, sourceId } = importRmrsln(createProject(), rmrslnFixture(), 'Synthetic.rmrsln');
        project.axes.x.label = '2theta';
        const plan = planRmrslnRecipe(project, rmrslnRecord(project, sourceId)!);
        expect(plan.status).toBe('review');
        expect(plan.issues).toEqual(expect.arrayContaining(['confirmAxis', 'wavelength']));
        expect(plan.settings).toEqual({ min_angle: 10, max_angle: 13.9 });
    });

    it('does not trust model, optics or generator fields as a substitute for the measured emission', () => {
        const { project, record, plan } = branch();
        delete project.extensions.diffractionRadiation;
        record.settings['PDInstrumentModel/Optics[0]/WavelengthKa1[0]'] = '1.54';
        record.settings['WPPF/Wavelength[0]/Value[0]'] = '0';
        expect(plan()).toMatchObject({ status: 'review', issues: ['wavelength'] });
        expect(plan().settings).not.toHaveProperty('wavelength');
    });

    it('requires manual input when the native mono tag conflicts with the archived instrument line', () => {
        const { record, plan } = branch();
        const component = 'PDInstrumentModel/EmissionArray[0]/Emission[0]/';
        record.settings[component + 'Wavelength[0]'] = '1.61';
        record.settings[component + 'Ratio[0]/Value[0]'] = '1';
        expect(plan()).toMatchObject({ status: 'review', issues: ['wavelength'] });
        expect(plan().settings).not.toHaveProperty('wavelength');
        record.settings[component + 'Wavelength[0]'] = '1.540593';
        expect(plan().settings?.wavelength).toBe(1.540593);
    });

    it('requires manual input when archived provenance reports unsupported radiation', () => {
        const { record, plan } = branch();
        record.report.push({ path: 'MeasuredProfile/radiation', status: 'unsupported', detail: 'rmrs.emissionInfo' });
        expect(plan()).toMatchObject({ status: 'review', issues: ['wavelength'] });
        expect(plan().settings).not.toHaveProperty('wavelength');
    });

    it('does not silently reduce an active five-line spectrum to a single wavelength or a doublet', () => {
        const { record, plan } = branch();
        for (let i = 0; i < 5; i++) {
            const component = 'PDInstrumentModel/EmissionArray[0]/Emission[' + i + ']/';
            record.settings[component + 'Wavelength[0]'] = String(1.54 + i / 1000);
            record.settings[component + 'Ratio[0]/Value[0]'] = '0.2';
        }
        record.settings['MeasuredProfile/MeasInfo/ErrorEstimationType'] = 'DEFAULT';
        record.settings['MeasuredProfile/MeasInfo/HasEsd'] = 'false';
        expect(plan()).toMatchObject({ status: 'review', issues: ['spectrum'], weightMode: 'uncertainty' });
        expect(plan().settings).not.toHaveProperty('wavelength');
    });

    it.each([
        { ...mono, source: 'User' },
        { ...mono, wavelengths_a: [1.54, 1.55], relative_intensity: [1, 0.5] },
        { ...mono, wavelengths_a: [0] },
        { ...mono, wavelengths_a: [NaN] },
        { ...mono, wavelengths_a: [5.1] },
        { ...mono, relative_intensity: [] },
        { ...mono, relative_intensity: [0] },
        { ...mono, wavelengths_a: [1.61] },
        { source: mono.source },
    ])('requires manual input on inconsistent radiation %j', radiation => {
        const { project, sourceId, plan } = branch();
        project.extensions.diffractionRadiation = { [sourceId]: radiation };
        expect(plan()).toMatchObject({ status: 'review', issues: ['wavelength'] });
        expect(plan().settings).not.toHaveProperty('wavelength');
    });

    it('ignores a stale single-line tag when the header describes mixed radiation', () => {
        const { record, plan } = branch();
        record.settings[generator + 'WaveType[0]'] = 'Ka1Ka2';
        expect(plan().settings).not.toHaveProperty('wavelength');
    });

    it.each([undefined, 0, -1, NaN, Infinity, 1e-200, 1e200])('rejects unusable 1/sigma² if even one sigma is %s', value => {
        const { source, plan } = branch();
        source.points[17].errorY = value;
        expect(plan()).toMatchObject({ status: 'review', weightMode: 'counting', issues: ['sigma'] });
    });

    it.each(['constant', 'none'] as const)('does not present a %s override as imported uncertainties', mode => {
        const { source, plan } = branch();
        source.uncertainty!.y = { mode, value: 1 };
        expect(plan()).toMatchObject({ status: 'review', weightMode: 'counting', issues: ['sigma'] });
    });

    it('uses the APIO counting default when the archive has no third column', () => {
        const f = rmrslnFixture();
        f.selected!.measurement.sigma = null;
        const { project, sourceId } = importRmrsln(createProject(), f, 'Synthetic.rmrsln');
        const result = planRmrslnRecipe(project, rmrslnRecord(project, sourceId)!);
        expect(result.weightMode).toBe('counting');
        expect(result.issues).not.toContain('sigma');
    });

    it('never promotes an archived curve or unrelated measurement to a raw source', () => {
        const { project, record, source, plan } = branch();
        const curveId = record.curveDatasetIds[0].id;
        expect(planRmrslnRecipe(project, { ...record, measurementDatasetId: curveId, curveDatasetIds: [] }).status).toBe('blocked');
        expect(planRmrslnRecipe(project, { ...record, branchId: 'other' }).status).toBe('blocked');
        source.role = 'derived';
        expect(plan().issues).toContain('source');
        source.role = 'raw';
        source.points.pop();
        expect(plan().issues).toContain('source');
        project.datasets.shift();
        expect(plan()).toMatchObject({ status: 'blocked', issues: ['source'] });
        expect(plan()).not.toHaveProperty('settings');
    });

    it('blocks processed curves both by import flag and conflicting preserved processing metadata', () => {
        const { record, plan } = branch();
        record.processed = true;
        expect(plan()).toMatchObject({ status: 'blocked', issues: ['processed'] });
        record.processed = false;
        record.settings['MeasuredProfile/Smoothed'] = 'true';
        expect(plan().issues).toContain('processed');
        expect(plan()).not.toHaveProperty('settings');
    });

    it.each([
        ['AxisName', 'Omega', 'axis'], ['AxisName', 'Theta', 'axis'], ['PositionUnit', 'rad', 'axis'],
        ['IntensityUnit', 'cps', 'units'], ['IntensityUnit', 'arbitrary', 'units'],
    ])('blocks conflicting header %s=%s', (field, value, issue) => {
        const { record, plan } = branch();
        record.settings[scan + field + '[0]'] = value;
        expect(plan()).toMatchObject({ status: 'blocked', issues: [issue] });
        expect(plan()).not.toHaveProperty('settings');
    });

    it('does not invent missing angle or intensity units or override changed dataset units', () => {
        const { project, sourceId, record, plan } = branch();
        project.extensions.datasetUnits = { [sourceId]: { x: 'rad', y: 'cps' } };
        expect(plan().issues).toEqual(expect.arrayContaining(['axis', 'units']));
        record.xUnit = '';
        record.yUnit = '';
        project.extensions.datasetUnits = { [sourceId]: { x: 'deg', y: 'counts' } };
        expect(plan().issues).toEqual(expect.arrayContaining(['axis', 'units']));
    });

    it.each([10, 9.9, NaN, Infinity])('blocks repeated, descending or nonfinite coordinate %s without sorting', value => {
        const { source, plan } = branch();
        source.points[1].x = value;
        expect(plan()).toMatchObject({ status: 'blocked', issues: ['grid'] });
        expect(source.points[1].x).toBe(value);
    });

    it('uses the full supported 0..170° domain, neither dropping nor clipping outlying measurements', () => {
        const { source, plan } = branch(), last = source.points.at(-1)!;
        source.points[0].x = 0;
        last.x = 170;
        expect(plan().settings).toMatchObject({ min_angle: 0, max_angle: 170 });
        last.x = 170.001;
        expect(plan().issues).toContain('grid');
        expect(plan()).not.toHaveProperty('settings');
        last.x = 170;
        source.points[0].x = -0.01;
        expect(plan().issues).toContain('grid');
    });

    it.each([-1, NaN, Infinity, 0])('blocks invalid intensities or no positive signal %s', value => {
        const { source, plan } = branch();
        if (value === 0)
            for (const point of source.points) point.y = 0;
        source.points[0].y = value;
        expect(plan()).toMatchObject({ status: 'blocked', issues: ['intensity'] });
        expect(plan()).not.toHaveProperty('settings');
    });
});
