export interface ArchiveReplayRequest {
    archiveSha256: string;
    branch: string;
    bytes: Uint8Array;
}

export interface ArchiveReplay {
    version: 1;
    method: 'archived-signed-eq17-obs-doublet-t0-v1';
    archive_sha256: string;
    branch_id: string;
    request_sha256: string;
    x_deg: number[];
    archived_peaks: number[];
    projected: number[];
    weighted_rel_pct: number;
    max_abs_error: number;
    max_point_index: number;
    points: number;
    rows: number;
    negative_eta_rows: number;
    out_of_domain_eta_rows: number;
    zero_area_rows: number;
    outside_grid_rows: number;
    negative_points: number;
    negative_line_terms: number;
}

const sha = (v: unknown) => typeof v === 'string' && v.length === 64 && /^[a-f0-9]+$/.test(v);
const count = (v: number, max: number) => Number.isSafeInteger(v) && 0 <= v && v <= max;
const nonnegative = (v: number) => Number.isFinite(v) && v >= 0;
const bad = (): never => { throw new Error('RMRS_REPLAY_RESULT'); };

export function validateArchiveReplayRequest(r: ArchiveReplayRequest) {
    if (!r || !(r.bytes instanceof Uint8Array) || r.bytes.length === 0 || r.bytes.length > 64 * 1024 * 1024
        || !sha(r.archiveSha256) || typeof r.branch !== 'string' || r.branch.length > 512
        || /[^0-9/]/.test(r.branch) || !/^(?:0|[1-9][0-9]*)(?:\/(?:0|[1-9][0-9]*))*$/.test(r.branch)) {
        throw new Error('RMRS_REPLAY_REQUEST');
    }
}

/** Validate the native receipt; optional reference arrays are the exact
 * selected inspection arrays, never a renderer-derived scan. */
export function readArchiveReplay(value: unknown, req: ArchiveReplayRequest,
    grid?: readonly number[], archived?: readonly number[]): ArchiveReplay {
    const r = value as ArchiveReplay | null;
    if (!r || typeof r !== 'object' || Array.isArray(r) || Object.keys(r).length !== 19
        || r.version !== 1 || r.method !== 'archived-signed-eq17-obs-doublet-t0-v1'
        || r.archive_sha256 !== req.archiveSha256 || r.branch_id !== req.branch || !sha(r.request_sha256)
        || !count(r.points, 200_000) || r.points < 2 || !count(r.rows, 65_536) || r.rows < 1
        || r.points * r.rows * 2 > 16_000_000
        || ![r.negative_eta_rows, r.out_of_domain_eta_rows, r.zero_area_rows, r.outside_grid_rows].every(v => count(v, r.rows))
        || r.negative_eta_rows > r.out_of_domain_eta_rows || !count(r.negative_points, r.points)
        || !count(r.negative_line_terms, r.points * r.rows * 2)
        || !nonnegative(r.weighted_rel_pct) || !nonnegative(r.max_abs_error) || !count(r.max_point_index, r.points - 1)
        || ![r.x_deg, r.archived_peaks, r.projected].every(v => Array.isArray(v) && v.length === r.points)
        || grid !== undefined && grid.length !== r.points
        || archived !== undefined && archived.length !== r.points) bad();
    if (!r) return bad();
    let negative = 0;
    for (let i = 0; i < r.points; i++) {
        const x = r.x_deg[i], a = r.archived_peaks[i], p = r.projected[i];
        if (!nonnegative(x) || x >= 180 || i > 0 && x <= r.x_deg[i - 1]
            || !Number.isFinite(a) || !Number.isFinite(p)
            || grid !== undefined && !Object.is(grid[i], x)
            || archived !== undefined && !Object.is(archived[i], a)) bad();
        if (p < 0) negative++;
    }
    if (negative !== r.negative_points) bad();
    return r;
}