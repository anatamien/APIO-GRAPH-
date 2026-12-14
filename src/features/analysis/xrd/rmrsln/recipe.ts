import type { ProjectDocument } from '../../../../domain/model';
import type { RmrslnRecord } from './types';
import { validRmrslnRecord } from './validation';
import type { XrdRadiationLine } from '../types';
import { validRadiationLines } from '../spectrum';

export type RmrslnRecipeIssue = 'source' | 'processed' | 'axis' | 'grid' | 'intensity' | 'units'
    | 'confirmAxis' | 'wavelength' | 'spectrum' | 'spectrumApproximation' | 'sigma';

export type RmrslnRecipePlan = {
    sourceId: string;
    weightMode: 'counting' | 'uncertainty';
    issues: readonly RmrslnRecipeIssue[];
} & (
    | { status: 'blocked'; settings?: never }
    | { status: 'ready' | 'review'; settings: { min_angle: number; max_angle: number; wavelength?: number; radiation_lines?: XrdRadiationLine[] } }
);

type SourceProject = Pick<ProjectDocument, 'datasets' | 'extensions'>;

const scan = 'MeasuredProfile/DataHeader/ScanInformation/';
const generator = 'MeasuredProfile/DataHeader/XrayGenerator/';
const corrections = ['LPCorrected', 'AbsorptionCorrected', 'Smoothed', 'BGEliminated', 'KbEliminated', 'Ka2Eliminated'];
const object = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const entry = (map: unknown, key: string) => object(map) && Object.hasOwn(map, key) ? map[key] : undefined;
const degrees = (unit: unknown) => typeof unit === 'string' && /^(?:deg|degrees?|°)$/i.test(unit.trim());
const counts = (unit: unknown) => typeof unit === 'string' && /^counts?$/i.test(unit.trim());

function powderAxis(axis: string) {
    // Same coupled axes as the native powder scan reader; degrees alone do not identify an axis.
    const normalized = axis.toLowerCase().replace(/[\s/_-]/g, '').replaceAll('θ', 'theta');
    return /^(?:two|2)theta(?:theta|omega)?$/.test(normalized);
}

function usableSigma(sigma?: number): boolean {
    if (sigma === undefined || !Number.isFinite(sigma) || sigma <= 0) return false;
    const weight = 1 / (sigma * sigma); // Match xrdRequest, including overflow and underflow.
    return Number.isFinite(weight) && weight > 0;
}

function storedCuKaFive(settings: RmrslnRecord['settings']): XrdRadiationLine[] | undefined {
    // Only the verified versioned Rigaku profile. Never guess a wavelength from an optics title.
    if (settings['PDInstrumentModel/EmissionName[0]'] !== 'CuKa_5') return;
    if (Object.keys(settings).some(key => /^PDInstrumentModel#|^PDInstrumentModel\/EmissionName\[[1-9]|^PDInstrumentModel\/EmissionArray\[[1-9]/.test(key))) return;
    const prefix = 'PDInstrumentModel/EmissionArray[0]/Emission[';
    const entries = Object.keys(settings).filter(key => key.startsWith(prefix) && key.endsWith('/Wavelength[0]'));
    if (entries.length !== 5) return;
    const number = (v: string | undefined) => v && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(v) ? Number(v) : NaN;
    const lines = Array.from({ length: 5 }, (_, i) => {
        const path = prefix + i + ']/';
        const wavelength_a = number(settings[path + 'Wavelength[0]']);
        const refined = number(settings[path + 'RefinableWavelength[0]/Value[0]']);
        return { wavelength_a: wavelength_a === refined ? wavelength_a : NaN, relative_intensity: number(settings[path + 'Ratio[0]/Value[0]']) };
    });
    return validRadiationLines(lines) ? lines : undefined;
}

/** Never approximate an archived multi-line source by picking its strongest line. */
function radiationIssue({ settings, report }: RmrslnRecord, radiation: unknown): number | 'spectrum' | 'wavelength' {
    const groups = new Map<string, number>();
    let ambiguous = false, explicitLine: number | undefined;
    for (const key of Object.keys(settings)) {
        const match = /^(PDInstrumentModel(?:#\d+)?\/EmissionArray\[\d+\])\/Emission\[\d+\]\/Wavelength\[0\]$/.exec(key);
        if (!match) continue;
        const ratio = Number(settings[key.replace(/Wavelength\[0\]$/, 'Ratio[0]/Value[0]')]);
        if (ratio === 0) continue;
        const wavelength = Number(settings[key]);
        if (!Number.isFinite(ratio) || ratio < 0 || !Number.isFinite(wavelength) || wavelength <= 0) {
            ambiguous = true;
            continue;
        }
        const count = (groups.get(match[1]) ?? 0) + 1;
        if (count > 2) return 'spectrum';
        groups.set(match[1], count);
        explicitLine = wavelength;
        if (count > 1 || groups.size > 1) ambiguous = true;
    }

    // Only the native measurement reader's explicit Ka1 header has a documented unit (Å).
    if (ambiguous || report.some(item => item.path === 'MeasuredProfile/radiation' && item.status === 'unsupported')
        || !object(radiation) || radiation.source !== 'RMRSln header Ka1'
        || !Array.isArray(radiation.wavelengths_a) || radiation.wavelengths_a.length !== 1
        || !Array.isArray(radiation.relative_intensity) || radiation.relative_intensity.length !== 1
        || radiation.relative_intensity[0] !== 1)
        return 'wavelength';
    const value = radiation.wavelengths_a[0], waveType = settings[generator + 'WaveType[0]'];
    const first = settings[generator + 'WavelengthKalpha1[0]'];
    if (typeof value !== 'number' || !Number.isFinite(value) || value < 0.1 || value > 5
        || waveType !== undefined && waveType !== 'Ka1'
        || first !== undefined && Number(first) !== value
        || explicitLine !== undefined && explicitLine !== value
        || settings[generator + 'WaveType[1]'] !== undefined || settings[generator + 'WavelengthKalpha1[1]'] !== undefined)
        return 'wavelength';
    return value;
}

/**
 * Propose a fresh, reviewable APIO draft, not a reconstruction of the Rigaku fit.
 * The current measured points are authoritative. The archive hash identifies an
 * import, not a checksum over subsequent edits to those points.
 */
export function planRmrslnRecipe(project: SourceProject, record: RmrslnRecord): RmrslnRecipePlan {
    const sourceId = record.measurementDatasetId, { extensions } = project;
    const stored = entry(extensions.rmrslnImports, sourceId);
    const matches = project.datasets.filter(dataset => dataset.id === sourceId), source = matches[0];
    const blocked = (...issues: RmrslnRecipeIssue[]): RmrslnRecipePlan =>
        ({ status: 'blocked', sourceId, weightMode: 'counting', issues });
    if (!sourceId || matches.length !== 1 || source.role !== 'raw' || source.source.kind !== 'import'
        || !validRmrslnRecord(stored) || stored.measurementDatasetId !== sourceId
        || stored.archiveSHA256 !== record.archiveSHA256 || stored.branchId !== record.branchId
        || stored.pointCount !== source.points.length || stored.curveDatasetIds.some(c => c.id === sourceId)
        || entry(extensions.importedSnapshots, sourceId) !== undefined)
        return blocked('source');

    const { settings } = stored, { points } = source;
    const issues: RmrslnRecipeIssue[] = [];
    if (stored.processed || corrections.some(flag => {
        const value = settings['MeasuredProfile/' + flag];
        return value !== undefined && !/^(?:false|0)$/i.test(value.trim());
    })) issues.push('processed');

    const units = entry(extensions.datasetUnits, sourceId), axis = settings[scan + 'AxisName[0]']?.trim();
    if (!degrees(stored.xUnit) || !object(units) || !degrees(units.x)
        || !degrees(settings[scan + 'PositionUnit[0]'] ?? stored.xUnit)
        || settings[scan + 'PositionUnit[1]'] !== undefined || settings[scan + 'AxisName[1]'] !== undefined
        || axis && !powderAxis(axis)) issues.push('axis');
    if (!counts(stored.yUnit) || !object(units) || !counts(units.y)
        || !counts(settings[scan + 'IntensityUnit[0]'] ?? stored.yUnit)
        || settings[scan + 'IntensityUnit[1]'] !== undefined) issues.push('units');

    let grid = true, intensity = true, signal = false;
    let sigma = stored.sigmaStored && source.uncertainty?.y.mode === 'per-point';
    let previous = -Infinity;
    for (const point of points) {
        // Full observed interval, not the header grid, active viewport or an archived WPPF range.
        if (!Number.isFinite(point.x) || point.x < 0 || point.x > 170 || point.x <= previous) grid = false;
        previous = point.x;
        if (!Number.isFinite(point.y) || point.y < 0) intensity = false;
        if (point.y > 0) signal = true;
        if (sigma && !usableSigma(point.errorY)) sigma = false;
    }
    if (!grid) issues.push('grid');
    if (!intensity || !signal) issues.push('intensity');
    if (issues.length) return blocked(...issues);

    if (!axis) issues.push('confirmAxis');
    const radiation = radiationIssue(stored, entry(extensions.diffractionRadiation, sourceId));
    const radiation_lines = radiation === 'spectrum' ? storedCuKaFive(settings) : undefined;
    if (typeof radiation !== 'number') issues.push(radiation_lines ? 'spectrumApproximation' : radiation);
    if (stored.sigmaStored && !sigma) issues.push('sigma');
    return {
        status: issues.length ? 'review' : 'ready', sourceId, weightMode: sigma ? 'uncertainty' : 'counting', issues,
        settings: {
            min_angle: points[0].x, max_angle: points[points.length - 1].x,
            ...(typeof radiation === 'number' ? { wavelength: radiation } : {}),
            ...(radiation_lines ? { radiation_lines } : {}),
        },
    };
}
