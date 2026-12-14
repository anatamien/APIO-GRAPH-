import { useLayoutEffect, useRef, useState } from 'react';
import { Select, type T } from '../../../app/controls';
import { XrdClient } from './client';
import { isRmrsRefinedCell } from './rmrsln/cell';
import type { FixedAdpStructureInspectReport, StructureInspectReport } from './structureInspectTransport';
import type { XrdCif } from './types';
import { hasVestaHeader, type VestaPreviewReport } from './vestaPreviewTransport';
import './structureInspectTranslations';
import './structureInspection.css';

type Report = StructureInspectReport | FixedAdpStructureInspectReport;
type Alternative = 'preview' | 'fixedAdp';
type Inspection = { phase: XrdCif } & (
    | { status: 'pending' }
    | { status: 'review'; copy: VestaPreviewReport }
    | { status: 'ready'; report: Report; copy?: VestaPreviewReport }
    | { status: 'failed'; code: string; offer?: Alternative }
);

// One reader for all phase rows. A result belongs only to the same phase list
// and request generation, even when two files have the same display name.
export function useStructureInspection(phases: XrdCif[]) {
    const [client] = useState(() => new XrdClient());
    const generation = useRef(0);
    const [current, setCurrent] = useState<Inspection>();
    useLayoutEffect(() => {
        setCurrent(undefined);
        return () => {
            generation.current++;
            client.cancel();
        };
    }, [client, phases]);

    function dismiss() {
        generation.current++;
        client.cancel();
        setCurrent(undefined);
    }
    async function inspect(phase: XrdCif, step: 'original' | Alternative | 'copy' = 'original') {
        if (isRmrsRefinedCell(phase.text)) return;
        const active = current?.phase === phase ? current : undefined;
        if ((step === 'preview' || step === 'fixedAdp') && (active?.status !== 'failed' || active.offer !== step)) return;
        const copy = step === 'copy' && active?.status === 'review' ? active.copy : undefined;
        if (step === 'copy' && !copy) return;
        const token = ++generation.current;
        setCurrent({ phase, status: 'pending' });
        try {
            if (step === 'preview') {
                const preview = await client.run({ action: 'preview-vesta-operations-v1', request: { version: 1, cif: phase.text } });
                if (generation.current === token) setCurrent({ phase, status: 'review', copy: preview });
                return;
            }
            const cif = copy?.normalized_cif ?? phase.text;
            const report = step === 'fixedAdp'
                ? await client.run({ action: 'inspect-structure-fixed-adp-v1', request: { version: 1, cif } })
                : await client.run({ action: 'inspect-structure-v1', request: { version: 1, cif } });
            if (copy && (report.source_sha256 !== copy.normalized_sha256 || report.operation_tag !== copy.operation_tag ||
                report.operation_sha256 !== copy.operation_sha256 || report.operation_count !== copy.operation_count)) {
                throw new Error('XRD_VESTA_RESULT');
            }
            if (generation.current === token) setCurrent({ phase, status: 'ready', report, copy });
        } catch (error) {
            if (generation.current !== token) return;
            if (error instanceof Error && error.name === 'AbortError') {
                setCurrent(undefined);
                return;
            }
            const code = (error instanceof Error ? error.message : String(error)).split(':', 1)[0];
            // An alternative is never a fallback for another alternative, including a VESTA copy.
            const anisotropic = code === 'XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED';
            let offer: Alternative | undefined;
            if (step === 'original') {
                if (anisotropic) offer = 'fixedAdp';
                else if (code === 'XRD_STRUCTURE_CIF' && hasVestaHeader(phase.text)) offer = 'preview';
            }
            setCurrent({ phase, status: 'failed', offer, code: step === 'fixedAdp' && anisotropic ? 'fixedUnsupported' : code });
        }
    }
    return { current, pending: current?.status === 'pending', inspect, dismiss };
}

function localized(t: T, code: string, fallback: string) {
    const key = 'cifCheck.' + code;
    const message = t(key);
    return message === key ? fallback : message;
}

type Props = {
    inspection: ReturnType<typeof useStructureInspection>;
    phase: XrdCif;
    native: boolean;
    disabled: boolean;
    t: T;
};

export function StructureInspection({ inspection, phase, native, disabled, t }: Props) {
    const active = inspection.current?.phase === phase ? inspection.current : undefined;
    const derived = isRmrsRefinedCell(phase.text);
    const offer = active?.status === 'failed' ? active.offer : undefined;
    const copy = active?.status === 'review' || active?.status === 'ready' ? active.copy : undefined;
    return <div className="xrd-structure-inspection">
        {active && active.status !== 'failed'
            ? <button type="button" onClick={inspection.dismiss}>
                {t(active.status === 'pending' ? 'cifCheck.cancel' : 'cifCheck.hide')}
            </button>
            : <button type="button" aria-label={t('cifCheck.inspect') + ': ' + phase.name}
                disabled={!native || disabled || derived} onClick={() => void inspection.inspect(phase)}>
                {t('cifCheck.inspect')}
            </button>}
        {(!native || derived) && <p className="analysis-note">{t(derived ? 'cifCheck.original' : 'cifCheck.desktop')}</p>}
        {active?.status === 'pending' && <p className="analysis-note" role="status">{t('cifCheck.pending')}</p>}
        {active?.status === 'failed' && <p className="analysis-note" role="alert">
            {localized(t, active.code, t('cifCheck.failure'))}
        </p>}
        {offer && <button type="button" disabled={!native || disabled} onClick={() => void inspection.inspect(phase, offer)}>
            {t(offer === 'fixedAdp' ? 'cifCheck.inspectFixed' : 'cifCheck.previewCopy')}
        </button>}
        {copy && <VestaReview copy={copy} t={t}/>}
        {active?.status === 'review' && <button type="button" disabled={!native || disabled}
            onClick={() => void inspection.inspect(phase, 'copy')}>{t('cifCheck.inspectCopy')}</button>}
        {active?.status === 'ready' && <InspectionReport report={active.report} t={t}/>}
    </div>;
}

function VestaReview({ copy, t }: { copy: VestaPreviewReport; t: T }) {
    return <section className="xrd-vesta-review" aria-label={t('cifCheck.copyTitle')}>
        <strong>{t('cifCheck.copyTitle')}</strong>
        <p className="analysis-note">{t('cifCheck.copyScope')}</p>
        <p>{t('cifCheck.operations')}: {copy.operation_count} · {t('cifCheck.replacements')}: {copy.replacement_count}</p>
        <ul>{copy.changes.map(change => <li key={change.line}>
            <p>{t('cifCheck.line')} {change.line} · {t('cifCheck.operation')} {change.operation_index + 1}</p>
            <code>{change.source} → {change.target}</code>
        </li>)}</ul>
        <details>
            <summary>{t('cifCheck.copyHashes')}</summary>
            <p>{t('cifCheck.shaSource')}: <code>{copy.source_sha256}</code></p>
            <p>{t('cifCheck.shaCopy')}: <code>{copy.normalized_sha256}</code></p>
        </details>
    </section>;
}

function InspectionReport({ report, t }: { report: Report; t: T }) {
    const [selected, setSelected] = useState('0');
    const { declared_names: names, cell, sites, limits } = report;
    const site = sites[Number(selected)];
    const fixed = 'fixed_anisotropic_count' in report;
    const declared = [names.number && '№ ' + names.number, names.hermann_mauguin, names.hall && 'Hall: ' + names.hall]
        .filter(Boolean).join(' · ');
    const ionic = report.notes.includes('XRD_STRUCTURE_IONIC_SCATTERING_UNSUPPORTED');
    return <section className="xrd-structure-report">
        <p className="analysis-note cif-inspection-scope">{t('cifCheck.scopeBrief')}</p>
        <div className="cif-cell-summary">
            <p>a, b, c (Å): {cell.lengths_a.join(' / ')}</p>
            <p>α, β, γ (°): {cell.angles_deg.join(' / ')}</p>
            {declared && <p>{t('cifCheck.declared')}: {declared}</p>}
            <p>{t('cifCheck.operations')}: {report.operation_count}</p>
            <p>{t('cifCheck.positions')}: {report.expanded_atom_count}</p>
            {fixed && <p>{t('cifCheck.tensorCount')}: {report.fixed_anisotropic_count}</p>}
        </div>
        {ionic && <p className="analysis-note">{t('cifCheck.ionic')}</p>}
        {report.diagnostic_codes.length > 0 && <p className="analysis-note">{t('cifCheck.issues')}: {
            report.diagnostic_codes.map(code => localized(t, code, code)).join('; ')
        }</p>}
        <Select label={t('cifCheck.site')} layout="stack" value={selected} onChange={setSelected}
            items={sites.map(s => [String(s.index), (s.index + 1) + '. ' + s.label])}/>
        <div>
            <p>x, y, z: {site.fractional.join(' / ')}</p>
            <p>{t('cifCheck.multiplicity')}: {site.multiplicity}</p>
            {site.stabilizer_count !== null && <p>{t('cifCheck.stabilizer')}: {site.stabilizer_count}</p>}
            {site.fractional_basis === null
                ? <p>{localized(t, site.motion_refusal!, t('cifCheck.basisFailure'))}</p>
                : !site.fractional_basis.length
                    ? <p>{t('cifCheck.fixed')}</p>
                    : <p>{t('cifCheck.directions')}: {site.fractional_basis.map(v => '(' + v.join(', ') + ')').join('; ')}</p>}
        </div>
        <ul>{site.occupants.map(atom => <li key={atom.index}>
            <strong>{atom.label} ({atom.element})</strong>
            <p>{t('cifCheck.occupancy')}: {atom.occupancy} · {'fixed_anisotropic' in atom && atom.fixed_anisotropic
                ? t('cifCheck.tensor')
                : <>Biso: {atom.b_iso_a2} Å²</>}</p>
            <p>{t('cifCheck.oxidation')}: {atom.oxidation}</p>
        </li>)}</ul>
        <p className="analysis-note">{t(fixed ? 'cifCheck.fixedDefaults' : 'cifCheck.defaultsBrief')}</p>
        <details>
            <summary>{t('cifCheck.provenance')}</summary>
            <p className="analysis-note">{t('cifCheck.scope')}</p>
            <p className="analysis-note">{t(fixed ? 'cifCheck.fixedDefaults' : 'cifCheck.defaults')}</p>
            <p>{t('cifCheck.listed')} <code>{report.operation_tag}</code></p>
            <p>{t(fixed ? 'cifCheck.fixedLocal' : 'cifCheck.local')}</p>
            <p>{t('cifCheck.shaSource')}: <code>{report.source_sha256}</code></p>
            <p>{t('cifCheck.shaOperations')}: <code>{report.operation_sha256}</code></p>
            <p>{t('cifCheck.limits')} ({report.engine_version}, v{report.version}): {limits.max_cif_bytes} {t('cifCheck.bytes')};
                {' '}{t('cifCheck.tokens')}: {limits.max_tokens}; {t('cifCheck.operationsLimit')}: {limits.max_operations};
                {' '}{t('cifCheck.sites')}: {limits.max_sites}; {t('cifCheck.expanded')}: {limits.max_expanded_atoms};
                {' '}{t('cifCheck.report')}: {limits.max_report_bytes} {t('cifCheck.bytes')}.</p>
        </details>
    </section>;
}
