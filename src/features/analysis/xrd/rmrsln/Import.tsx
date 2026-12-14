import { useEffect, useRef, useState } from 'react';
import { FileButton, Select } from '../../../../app/controls';
import { XrdClient } from '../client';
import type { RmrslnProject, RmrslnRecord } from './types';
import { RmrslnReport } from './Report';
import { RmrslnReplayPreview } from './ReplayPreview';
import { readArchiveReplay, type ArchiveReplay } from './replayTransport';
import './replayTransportTranslations';
export function RmrslnImport({ disabled, onImport, onBusy, t }: {
    disabled: boolean;
    onBusy: (busy: boolean) => void;
    onImport: (result: RmrslnProject, name: string) => void;
    t: (key: string) => string;
}) {
    const client = useRef(new XrdClient()), generation = useRef(0);
    const [file, setFile] = useState<{
        name: string;
        bytes: Uint8Array;
    }>(), [catalog, setCatalog] = useState<RmrslnProject>(), [branch, setBranch] = useState(''), [busy, setBusy] = useState(false), [error, setError] = useState('');
    const [replay, setReplay] = useState<ArchiveReplay>();
    const [replaying, setReplaying] = useState(false);
    const cancel = () => {
        generation.current++;
        client.current.cancel();
        setBusy(false);
        setReplaying(false);
        setReplay(undefined);
    };
    useEffect(() => { onBusy(busy); return () => onBusy(false); }, [busy, onBusy]);
    useEffect(() => () => { generation.current++; client.current.cancel(); }, []);
    const run = async (bytes: Uint8Array, selected: string | null) => {
        cancel();
        const token = ++generation.current;
        setError('');
        setBusy(true);
        try {
            const result = await client.current.run({ action: 'rmrsln', bytes, branch: selected });
            if (token === generation.current) {
                setCatalog(result);
                if (!selected)
                    setBranch(result.branches[0]?.id ?? '');
            }
        }
        catch (e) {
            if (token === generation.current && !(e instanceof DOMException && e.name === 'AbortError'))
                setError(e instanceof Error ? e.message : String(e));
        }
        finally {
            if (token === generation.current)
                setBusy(false);
        }
    };
    const open = async (input: File | undefined) => {
        if (!input)
            return;
        cancel();
        const token = ++generation.current;
        setCatalog(undefined);
        setError('');
        if (input.size > 64 * 1024 * 1024) {
            setError('RMRS_LIMIT');
            return;
        }
        const bytes = new Uint8Array(await input.arrayBuffer());
        if (token !== generation.current)
            return;
        setFile({ name: input.name, bytes });
        await run(bytes, null);
    };
    const selected = catalog?.selected;
    const target = selected?.curves.find(c => c.path === 'WPPF/Profile');
    const canReplay = selected && target && file && catalog
        && selected.id === branch && selected.measurement.sigma && !selected.measurement.processed
        && selected.settings['WPPF/DoneAutoWPPFRefinement[0]'] === 'true'
        && selected.settings['WPPF/ProfileModelType[0]'] === 'PSEUDO_VOIGT';
    const compare = async () => {
        if (!canReplay || !catalog || !file || !selected || !target || busy || disabled) return;
        const request = { bytes: file.bytes, archiveSha256: catalog.archive_sha256, branch: selected.id };
        cancel();
        const token = ++generation.current;
        setError('');
        setReplaying(true);
        setBusy(true);
        try {
            const result = await client.current.run({ action: 'rmrsln-preview-v1', request });
            if (token === generation.current) {
                setReplay(readArchiveReplay(result, request, selected.measurement.x, target.y));
            }
        } catch (e) {
            if (token === generation.current && !(e instanceof DOMException && e.name === 'AbortError')) {
                setError(e instanceof Error ? e.message : String(e));
            }
        } finally {
            if (token === generation.current) {
                setBusy(false);
                setReplaying(false);
            }
        }
    };
    const record: RmrslnRecord | undefined = selected && file && catalog ? { version: 1, archiveSHA256: catalog.archive_sha256, sourceName: file.name, branchId: selected.id, branchName: selected.name, measurementDatasetId: '', curveDatasetIds: [], pointCount: selected.measurement.x.length, sigmaStored: !!selected.measurement.sigma, processed: selected.measurement.processed, xUnit: selected.measurement.x_unit, yUnit: selected.measurement.y_unit, settings: selected.settings, report: selected.report } : undefined;
    return <div className="rmrsln-import">
  <FileButton label={t('rmrs.open')} accept=".rmrsln" disabled={disabled || busy} onFiles={files => void open(files?.[0]).catch(e => setError(String(e)))}/>
  {catalog && file && <><Select layout="stack" label={t('rmrs.branch')} value={branch} items={catalog.branches.map(b => [b.id, `${b.name} · ${b.id}`])} disabled={busy} onChange={id => { cancel(); setBranch(id); setCatalog({ ...catalog, selected: null }); }}/>{!selected && <button disabled={disabled || busy || !branch} onClick={() => void run(file.bytes, branch)}>{t('rmrs.inspect')}</button>}</>}
  {busy && <div role="status">{t(replaying ? 'rmrs.replayRunning' : 'rmrs.reading')} <button onClick={cancel}>{t('cancel')}</button></div>}
  {error && <p role="alert" className="analysis-error">{t(error.split(':')[0])}</p>}
  {record && catalog && file && <>
    <button className="primary" disabled={disabled || busy} onClick={() => { onImport(catalog, file.name); cancel(); setCatalog(undefined); setFile(undefined); }}>{t('rmrs.add')}</button>
    {canReplay && <button type="button" disabled={disabled || busy} onClick={() => void compare()}>{t('rmrs.replayCompare')}</button>}
    {replay && <RmrslnReplayPreview xDeg={replay.x_deg} archivedPeaks={replay.archived_peaks}
      projected={replay.projected} weightedRelPct={replay.weighted_rel_pct}
      outsideEtaRows={replay.out_of_domain_eta_rows} negativePoints={replay.negative_points}
      negativeLineTerms={replay.negative_line_terms} t={t}/>}
    <RmrslnReport record={record} t={t}/>
  </>}
 </div>;
}
