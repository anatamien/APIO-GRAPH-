import type { ImportedXrdScan } from '../types';
export interface RmrslnItem {
    path: string;
    status: 'exact' | 'archive' | 'unsupported';
    detail: string;
}
export interface RmrslnBranch {
    id: string;
    name: string;
    measurement: {
        x: number[];
        y: number[];
        sigma: number[] | null;
        radiation: ImportedXrdScan['radiation'] | null;
        x_unit: string;
        y_unit: string;
        processed: boolean;
    };
    curves: {
        path: string;
        x: number[];
        y: number[];
    }[];
    settings: Record<string, string>;
    report: RmrslnItem[];
}
export interface RmrslnProject {
    version: 1;
    archive_sha256: string;
    branches: {
        id: string;
        name: string;
    }[];
    selected: RmrslnBranch | null;
}
export interface RmrslnRecord {
    version: 1;
    archiveSHA256: string;
    sourceName: string;
    branchId: string;
    branchName: string;
    measurementDatasetId: string;
    curveDatasetIds: {
        id: string;
        path: string;
    }[];
    pointCount: number;
    sigmaStored: boolean;
    processed: boolean;
    xUnit: string;
    yUnit: string;
    settings: Record<string, string>;
    report: RmrslnItem[];
}
