import { expect, it } from 'vitest';
import { createCoordinates, yAxisTitleInset } from '../../src/domain/geometry';
import { createProject } from '../../src/domain/model';

it('reserves an automatic gutter for the larger title without changing an explicit frame', () => {
    const project = createProject();
    project.page.paddingPx = 0;
    const original = createCoordinates(project, 900, 600);
    const larger = { ...project, axes: { ...project.axes, y: { ...project.axes.y, labelSizePt: 18 } } };
    expect(yAxisTitleInset(12)).toBe(17);
    expect(yAxisTitleInset(18)).toBe(25);
    expect(createCoordinates(larger, 900, 600).left).toBeGreaterThan(original.left);
    expect(createCoordinates(project, 900, 600)).toBe(original);

    const hidden = { ...larger, axes: { ...larger.axes, y: { ...larger.axes.y, label: '' } } };
    expect(createCoordinates(hidden, 900, 600)).toBe(original);
    const custom = { ...larger, extensions: { ...larger.extensions, plotFrame: [0.1, 0.1, 0.8, 0.9] } };
    const customCoordinates = createCoordinates(custom, 900, 600);
    expect([customCoordinates.left, customCoordinates.top, customCoordinates.right, customCoordinates.bottom]).toEqual([90, 60, 720, 540]);
});