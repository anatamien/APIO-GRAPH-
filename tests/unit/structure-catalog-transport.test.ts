import { describe, expect, it } from 'vitest';
import { assertFixedAdpStructureCatalogSummary, wireFixedAdpStructureCatalogRequest, assertStructureCatalogSummary, wireStructureCatalogRequest, type StructureCatalogRequest } from '../../src/features/analysis/xrd/structureCatalogTransport';

const request: StructureCatalogRequest = {
    version: 1, cif: 'data_x', source_sha256: 'a'.repeat(64), operation_sha256: 'b'.repeat(64),
    min_two_theta_deg: -0, max_two_theta_deg: 19.000000000000004, wavelength_a: 1.54,
};
const wire = { ...request, min_two_theta_deg: '-0', max_two_theta_deg: '19.000000000000004', wavelength_a: '1.54' };
const summary = {
    ...wire, method: 'signed-bragg-center-catalog-v1', catalog_sha256: 'c'.repeat(64),
    signed_center_count: 6, center_span_deg: [17.71, 17.71],
};
const { cif: _cif, ...safeSummary } = summary;
void _cif;

describe('signed Bragg catalog summary transport', () => {
    it('sends exact reviewed input and no extras', () => {
        expect(wireStructureCatalogRequest(request)).toEqual({ action: 'summarize-structure-catalog-v1', request: wire });
        expect(() => wireStructureCatalogRequest({ ...request, wavelength_a: NaN })).toThrow('XRD_STRUCTURE_CATALOG_REQUEST');
        expect(() => wireStructureCatalogRequest({ ...request, max_two_theta_deg: 180 })).toThrow('XRD_STRUCTURE_CATALOG_REQUEST');
        expect(() => wireStructureCatalogRequest({ ...request, operation_sha256: 'wrong' })).toThrow('XRD_STRUCTURE_CATALOG_REQUEST');
    });
    it('requires exact input and paired signed centers inside the range', () => {
        expect(() => assertStructureCatalogSummary(safeSummary, request)).not.toThrow();
        expect(() => assertStructureCatalogSummary({ ...safeSummary, signed_center_count: 0, center_span_deg: null }, request)).not.toThrow();
        for (const change of [
            { max_two_theta_deg: '19' }, { min_two_theta_deg: '0' }, { source_sha256: 'b'.repeat(64) },
            { catalog_sha256: 'wrong' }, { signed_center_count: 5 }, { signed_center_count: 65538 },
            { center_span_deg: [1, 21] }, { center_span_deg: [10, 4] }, { center_span_deg: null }, { cif: 'data_x' },
        ]) {
            expect(() => assertStructureCatalogSummary({ ...safeSummary, ...change }, request)).toThrow('XRD_STRUCTURE_CATALOG_RESULT');
        }
    });
});
it('separates fixed ADP catalogs without relaxing legacy response checks', () => {
    const fixed = { ...safeSummary, method: 'signed-bragg-center-catalog-fixed-adp-v1', fixed_anisotropic_count: 2 };
    expect(wireFixedAdpStructureCatalogRequest(request)).toEqual({ action: 'summarize-structure-catalog-fixed-adp-v1', request: wire });
    expect(() => assertFixedAdpStructureCatalogSummary(fixed, request)).not.toThrow();
    expect(() => assertStructureCatalogSummary(fixed, request)).toThrow('XRD_STRUCTURE_CATALOG_RESULT');
    for (const change of [{fixed_anisotropic_count: 0}, {fixed_anisotropic_count: 1.5},
        {fixed_anisotropic_count: 513}, {method: safeSummary.method}, {min_two_theta_deg: '0'}, {cif:'data_x'}]) {
        expect(() => assertFixedAdpStructureCatalogSummary({ ...fixed, ...change }, request)).toThrow('XRD_STRUCTURE_CATALOG_RESULT');
    }
});