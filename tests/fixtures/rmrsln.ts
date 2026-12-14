import { writeStoredZip } from '../../src/platform/storedZip';
import type { RmrslnProject } from '../../src/features/analysis/xrd/rmrsln/types';
export function rmrslnFixture(): RmrslnProject {
    const x = Array.from({ length: 40 }, (_, i) => 10 + i / 10), y = x.map((_, i) => 100 + i);
    return { version: 1, archive_sha256: 'a'.repeat(64), branches: [{ id: '0/1', name: 'Branch α' }], selected: { id: '0/1', name: 'Branch α', measurement: { x, y, sigma: x.map(() => 1.2345678901234567), radiation: null, x_unit: 'deg', y_unit: 'counts', processed: false }, curves: [{ path: 'WPPF/Profile', x: x.slice(), y: x.map(() => 12) }], settings: { 'WPPF/Rwp[0]': '0.042' }, report: [{ path: 'MeasuredProfile/RawProf', status: 'exact', detail: 'Stored x/y and optional third-column sigma retained without rescaling or rebuilding the grid.' }, { path: 'WPPF/Profile', status: 'archive', detail: 'Saved vendor curve, with its own original grid. No APIO recalculation has been performed.' }] } };
}
export function syntheticRmrsln(withSpectrum = false, withCell = false): Uint8Array {
    const tree = '<RootNode version="1.0.1.0"><TreeNodes><TreeNode><NodeText>Branch α</NodeText><TreeNodes><TreeNode><NodeObjectType>Rigaku.MeasuredProfileNode</NodeObjectType></TreeNode><TreeNode/></TreeNodes></TreeNode></TreeNodes></RootNode>';
    const f = rmrslnFixture().selected!, m = f.measurement, rows = m.x.map((x, i) => `${x}\t${m.y[i]}\t${m.sigma![i]}`).join('\n');
    const profile = (points: string, values: number) => `<Profile><NumberOfPoints>40</NumberOfPoints><NumberOfValues>${values}</NumberOfValues><Points>${points}</Points></Profile>`;
    const measured = `<NodeContent version="2.0.0.0"><MeasuredProfile><RawProf>${profile(rows, 2)}</RawProf><DataHeader><ScanInformation><PositionUnit>deg</PositionUnit><IntensityUnit>counts</IntensityUnit></ScanInformation></DataHeader></MeasuredProfile></NodeContent>`;
    const vendorProfile = profile(m.x.map(x => String(x)+'\t12').join('\n'), 1);
    const fit = `<NodeContent version="2.0.0.0"><WPPF><ProfileModelType>PSEUDO_VOIGT</ProfileModelType><Rwp>0.042</Rwp>${vendorProfile}${withCell ? '<Background>' + vendorProfile + '</Background>' : ''}</WPPF></NodeContent>`;
    const encode = new TextEncoder(), entries = new Map([['0Tree.xml', encode.encode(tree)], ['0/1/2/2.xml', encode.encode(measured)], ['0/1/3/3.xml', encode.encode(fit)]]);
    if (withSpectrum) {
        entries.set('0Tree.xml', encode.encode(tree.replace('<TreeNode/>', '<TreeNode/><TreeNode/>')));
        const lines = [1.53, 1.55, 1.54, 1.57, 1.56].map((wavelength, i) => `<Emission><Wavelength>${wavelength}</Wavelength><RefinableWavelength><Value>${wavelength}</Value></RefinableWavelength><Ratio><Value>${i + 1}</Value></Ratio><FWHM><Value>0.001</Value></FWHM></Emission>`).join('');
        entries.set('0/1/4/4.xml', encode.encode(`<NodeContent version="2.0.0.0"><PDInstrumentModel><EmissionName>CuKa_5</EmissionName><EmissionArray>${lines}</EmissionArray></PDInstrumentModel></NodeContent>`));
    }
    if (withCell) {
        const updatedTree = new TextDecoder().decode(entries.get('0Tree.xml'));
        entries.set('0Tree.xml', encode.encode(updatedTree.replace('</TreeNodes></TreeNode></TreeNodes>', '<TreeNode/></TreeNodes></TreeNode></TreeNodes>')));
        const cell = ['A', 'B', 'C', 'Alpha', 'Beta', 'Gamma'].map((key, i) => '<'+key+'><Value>'+[5.2, 5.2, 5.2, 90, 90, 90][i]+'</Value></'+key+'>').join('');
        entries.set((withSpectrum ? '0/1/5/5.xml' : '0/1/4/4.xml'), encode.encode('<NodeContent version="2.0.0.0"><PDSample><PhaseArray><Phase><Compound><SpaceGroupNo>1</SpaceGroupNo><SpaceGroupSymbol>P1</SpaceGroupSymbol><Cell>'+cell+'</Cell></Compound><PhaseIDInfo><Source>SRC_CIF_IMPORT</Source><CSDName>Cubic.cif</CSDName><CSDCardNo>data_Cubic</CSDCardNo></PhaseIDInfo><WPFProfile>'+vendorProfile+'</WPFProfile></Phase></PhaseArray></PDSample></NodeContent>'));
    }
    return writeStoredZip(entries, { maximumBytes: 1024 * 1024, maximumEntryBytes: 1024 * 1024, maximumEntries: 10, validPath: () => true, errorPrefix: 'FIXTURE' });
}
