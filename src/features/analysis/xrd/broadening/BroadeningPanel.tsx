import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { ActionButton, Check, Field, ParameterGroup, Select, type T } from '../../../../app/controls';
import { translate } from '../../../../app/i18n';
import { useUiPreferences } from '../../../../app/ui/UiPreferences';
import { dependencyIndex, dependentCalculations } from '../../../../domain/dependencies';
import type { ProjectDocument } from '../../../../domain/model';
import { calculationInputsUnchanged } from '../../recalculation';
import { calibrationScopeOf } from '../calibration/link';
import { validateCalibrationCalculation } from '../calibration/validation';
import { nativeXrdAvailable, XrdClient } from '../client';
import { rmrslnRecord } from '../rmrsln/operations';
import { broadeningRequest, runBroadening, type BroadeningParameters } from './operations';
import { BroadeningReport } from './Report';
import type { AssignedPeak, BroadeningResult } from './types';
import './translations';

type Props = {
    project: ProjectDocument;
    sourceId: string;
    initial?: BroadeningParameters;
    onApply: (parameters: BroadeningParameters, result: BroadeningResult) => void;
};

type Preview = { snapshot: ProjectDocument; parameters: BroadeningParameters; result: BroadeningResult };
const decimal = (s: string) => /^[+-]?(?:\d+(?:[.,]\d*)?|[.,]\d+)(?:[eE][+-]?\d+)?$/.test(s.trim())
    ? Number(s.trim().replace(',', '.')) : NaN;

/** Preserve assigned order, including holdout identities. Never sort or auto-pick peaks. */
export function parsePeakWindows(text: string, points: readonly { x: number }[]) {
    const lines = text.trim().split(/\r?\n/);
    if (lines.length < 5 || lines.length > 512 || !points.length) throw new Error('XRD_BROADENING_WINDOWS');
    const peaks: AssignedPeak[] = [], heldOut: number[] = [];
    let cursor = 0;
    for (const [i, line] of lines.entries()) {
        const columns = line.trim().split(/\s+/);
        const [lo, center, hi] = columns.slice(0, 3).map(decimal);
        const invalid = () => new Error('XRD_BROADENING_WINDOW: ' + i);
        if (columns.length !== 4 || !/^[01]$/.test(columns[3]) || !(lo < center && center < hi)
            || lo < points[0].x || hi > points[points.length - 1].x || (i > 0 && lo <= peaks[i - 1].range_deg[1])) throw invalid();
        while (cursor < points.length && points[cursor].x < lo) cursor++;
        const start = cursor;
        while (cursor < points.length && points[cursor].x <= hi) cursor++;
        if (cursor - start < 41 || cursor - start > 8192) throw invalid();
        if (columns[3] === '1') heldOut.push(i);
        peaks.push({ center_deg: center, range_deg: [lo, hi] });
    }
    if (heldOut.length < 2 || peaks.length - heldOut.length < 3 || heldOut.includes(0) || heldOut.includes(peaks.length - 1)) {
        throw new Error('XRD_BROADENING_SPLIT');
    }
    return { peaks, heldOut };
}

function draft(initial?: BroadeningParameters) {
    return {
        calibration: initial?.calibrationId ?? '', phase: initial?.phaseId ?? '',
        wavelength: initial ? String(initial.scope.wavelength) : '', zero: String(initial?.zeroBound ?? .15),
        mode: initial?.sigma.kind ?? 'dataset', sigma: initial?.sigma.kind === 'constant' ? String(initial.sigma.value) : '',
        windows: initial?.peaks.map(({ center_deg, range_deg: [lo, hi] }, i) =>
            `${lo} ${center_deg} ${hi} ${initial.heldOut.includes(i) ? 1 : 0}`).join('\n') ?? '',
    };
}

function explanation(message: string, t: T) {
    const key = message.split(':')[0], row = /^XRD_BROADENING_(?:WINDOW|PEAK|WIDTH_UNRESOLVED): (\d+)/.exec(message);
    const reason = t(key) === key ? t('XRD_BROADENING_RESULT') : t(key);
    return row ? `${t('broadening.row')} ${Number(row[1]) + 1}: ${reason}` : reason;
}

export function BroadeningPanel({ project, sourceId, initial, onApply }: Props) {
    const t = translate(useUiPreferences().language);
    const [form, setForm] = useState(() => draft(initial));
    const [matched, setMatched] = useState(false), [reviewed, setReviewed] = useState(false);
    const [preview, setPreview] = useState<Preview>(), [stage, setStage] = useState(''), [error, setError] = useState('');
    const client = useRef(new XrdClient()), version = useRef(0);
    const cancel = useCallback(() => {
        version.current++;
        client.current.cancel();
        setStage('');
        setPreview(undefined);
        setError('');
    }, []);
    const resetReview = useCallback(() => { cancel(); setMatched(false); setReviewed(false); }, [cancel]);
    const patch = (change: Partial<typeof form>) => { resetReview(); setForm(prev => ({ ...prev, ...change })); };
    const source = project.series.find(s => s.id === sourceId)?.datasetId ?? sourceId.replace(/^dataset:/, '');
    const dataset = project.datasets.find(d => d.id === source);
    useLayoutEffect(() => { setForm(draft(initial)); }, [sourceId, initial]);
    useLayoutEffect(() => {
        resetReview();
        return () => { version.current++; client.current.cancel(); };
    }, [resetReview, sourceId, source, initial, project.calculations, project.datasets, project.extensions,
        project.axes.x.unit, project.axes.y.unit]);

    const records = useMemo(() => {
        const index = dependencyIndex(project), affected = dependentCalculations(index, [source]);
        return project.calculations.filter(c => {
            const r = c.data?.xrdCalibration;
            return c.kind === 'xrd-calibration' && c.status === 'valid' && c.resultDatasetId !== source
                && !affected.has(c.id) && r?.validation.passed && r.validation.within_range && r.rank === 3
                && r.covariance && r.covariance_model !== 'residual-estimate'
                && !validateCalibrationCalculation(c, index.datasets).length;
        });
    }, [project, source]);
    const cal = records.find(c => c.id === form.calibration)?.data?.xrdCalibration;
    const windows = useMemo(() => {
        try { return { data: parsePeakWindows(form.windows, dataset?.points ?? []) }; }
        catch (e) { return { error: e instanceof Error ? e.message : 'XRD_BROADENING_WINDOWS' }; }
    }, [form.windows, dataset?.points]);
    const prepared = useMemo((): { parameters?: BroadeningParameters; reason?: string } => {
        if (!dataset || dataset.role !== 'raw') return { reason: 'XRD_BROADENING_SOURCE' };
        if (!cal) return { reason: form.calibration ? 'XRD_BROADENING_CALIBRATION_STALE' : 'broadening.choose' };
        if (decimal(form.wavelength) !== cal.request.wavelength) return { reason: 'XRD_BROADENING_SINGLE_LINE' };
        const phaseId = form.phase.trim(), zeroBound = decimal(form.zero);
        if (!phaseId || new TextEncoder().encode(phaseId).length > 128 || !(zeroBound >= 0 && zeroBound <= 1))
            return { reason: 'XRD_BROADENING_RECIPE' };
        if (!windows.data) return { reason: windows.error };
        const constant = decimal(form.sigma), record = rmrslnRecord(project, source);
        if (form.mode === 'constant' ? !(constant > 0 && Number.isFinite(constant)) : record && !record.sigmaStored)
            return { reason: 'XRD_BROADENING_OBSERVATIONS' };
        if (!matched || !reviewed) return { reason: 'broadening.confirm' };
        const parameters: BroadeningParameters = {
            version: 1, calibrationId: form.calibration, calibrationSourceSha256: cal.source_sha256,
            phaseId, scope: calibrationScopeOf(cal.request), reviewedIsolated: true, zeroBound, ...windows.data,
            sigma: form.mode === 'dataset' ? { kind: 'dataset' } : { kind: 'constant', value: constant },
        };
        try { broadeningRequest(project, sourceId, parameters); return { parameters }; }
        catch (e) { return { reason: e instanceof Error ? e.message : 'XRD_BROADENING_RECIPE' }; }
    }, [project, source, dataset, sourceId, cal, form, windows, matched, reviewed]);

    const native = nativeXrdAvailable();
    const run = async () => {
        if (!native || !prepared.parameters || stage) return;
        cancel();
        const token = version.current, parameters = structuredClone(prepared.parameters);
        setStage('calibrate');
        try {
            const result = await runBroadening(project, sourceId, parameters, client.current, step => {
                if (token === version.current) setStage(step || 'fit');
            });
            if (token === version.current) setPreview({ snapshot: project, parameters, result });
        } catch (e) {
            if (token === version.current && e instanceof Error && e.name !== 'AbortError') setError(e.message);
        } finally {
            if (token === version.current) setStage('');
        }
    };
    const apply = () => {
        if (!preview || !matched || !reviewed) return;
        try {
            if (!calculationInputsUnchanged(project, preview.snapshot)) throw new Error('MATH_PREVIEW_STALE');
            onApply(preview.parameters, preview.result);
            resetReview();
        } catch (e) { cancel(); setError(e instanceof Error ? e.message : 'XRD_BROADENING_RESULT'); }
    };
    const reason = !native ? 'broadening.desktop' : prepared.reason;
    return <div className="calibration-link" aria-busy={!!stage}>
        <ParameterGroup title={t('broadening.input')}>
            <Select layout="stack" label={t('broadening.calibration')} value={cal ? form.calibration : ''}
                items={[['', t('broadening.choose')], ...records.map(c => [c.id,
                    `${String(c.parameters.resultName ?? t('xrd-calibration'))} · ${c.data!.xrdCalibration!.range.join('–')}°`] as [string, string])]}
                onChange={calibration => patch({ calibration, wavelength: '' })}/>
            {!records.length && <p className="analysis-note">{t('broadening.missing')}</p>}
            {cal && <p className="analysis-note">{cal.request.instrument} · {cal.request.conditions} · Bragg–Brentano · λ = {cal.request.wavelength} Å</p>}
            <Field label={t('broadening.phase')}><input maxLength={128} value={form.phase} onChange={e => patch({ phase: e.target.value })}/></Field>
            <Field label={t('broadening.wavelength')}><input inputMode="decimal" value={form.wavelength} onChange={e => patch({ wavelength: e.target.value })}/></Field>
            <Field label={t('broadening.zero')}><input inputMode="decimal" value={form.zero} onChange={e => patch({ zero: e.target.value })}/></Field>
            <Select label={t('broadening.sigma')} value={form.mode} items={[['dataset', t('broadening.dataset')], ['constant', t('broadening.constant')]]}
                onChange={v => patch({ mode: v === 'constant' ? 'constant' : 'dataset' })}/>
            {form.mode === 'constant' && <Field label={t('broadening.constant')}><input inputMode="decimal" value={form.sigma} onChange={e => patch({ sigma: e.target.value })}/></Field>}
            <p className="analysis-note">{t('broadening.sigmaHint')}</p>
        </ParameterGroup>
        <ParameterGroup title={t('broadening.assigned')}>
            <p className="analysis-note">{t('broadening.format')}</p>
            <Field label={t('broadening.windows')}><textarea rows={6} maxLength={65536} value={form.windows} placeholder="29 30 31 0&#10;35 36 37 1"
                onChange={e => patch({ windows: e.target.value })}/></Field>
            <p className="analysis-note">{t('broadening.split')}</p>
            {windows.data && <p className="analysis-note">{t('broadening.training')}: {windows.data.peaks.length - windows.data.heldOut.length} · {t('broadening.holdout')}: {windows.data.heldOut.length}</p>}
            <Check label={t('broadening.match')} value={matched} onChange={v => { cancel(); setMatched(v); }}/>
            <Check label={t('broadening.review')} value={reviewed} onChange={v => { cancel(); setReviewed(v); }}/>
        </ParameterGroup>
        {error && <p role="alert" className="analysis-error">{explanation(error, t)}</p>}
        {!stage && reason && <p role="status" className="analysis-disabled-reason">{explanation(reason, t)}</p>}
        <div className="analysis-actions">
            <ActionButton type="button" className={preview ? '' : 'primary'} disabled={!!stage || !!reason} onClick={() => void run()}>
                {t(stage === 'calibrate' ? 'broadening.recheck' : stage ? 'calculating' : 'broadening.run')}
            </ActionButton>
            {stage && <button type="button" onClick={cancel}>{t('cancel')}</button>}
        </div>
        {preview && <>
            <BroadeningReport result={preview.result} t={t}/>
            <ActionButton type="button" className="primary full" onClick={apply}>{t(initial ? 'apply' : 'addResult')}</ActionButton>
        </>}
    </div>;
}
