// 64 块地在屏幕上怎么摆：一个 8 × 8 的格子，斜 45 度看下去是一个大菱形。
// 最早的 4 块地在正中间，之后买的地一圈一圈往外铺，所以花园不管有几块地看着都是居中的。
// 每一圈从最靠前（屏幕下方）的那块开始，左一块右一块地往后铺。

import { TILE_H, TILE_W } from '../art/SceneArt';

/** 格子每边几块 */
export const GRID = 8;

export interface Cell {
    col: number;
    row: number;
}

/** 第 i 块地（存档里的下标）在格子的哪一格 */
export const CELLS: Cell[] = buildCells();

function buildCells(): Cell[] {
    const mid = (GRID - 1) / 2;
    const cells: { col: number; row: number; ring: number; angle: number }[] = [];
    for (let row = 0; row < GRID; row++) {
        for (let col = 0; col < GRID; col++) {
            const dx = col - mid;
            const dy = row - mid;
            // 屏幕上的方向：sx 向右，sy 向上。angle 是偏离「正前方」多少，左边为负
            const sx = dx - dy;
            const sy = -(dx + dy);
            const angle = Math.atan2(sx, -sy);
            cells.push({ col, row, ring: Math.floor(Math.max(Math.abs(dx), Math.abs(dy))), angle });
        }
    }
    const near = (a: number, b: number) => Math.abs(a - b) < 1e-6;
    cells.sort((a, b) => {
        if (a.ring !== b.ring) {
            return a.ring - b.ring;
        }
        const fa = Math.abs(a.angle);
        const fb = Math.abs(b.angle);
        return near(fa, fb) ? a.angle - b.angle : fa - fb;
    });
    return cells.map(({ col, row }) => ({ col, row }));
}

/** 这一格的中心在花园里的位置（花园的原点在大菱形的中心） */
export function cellPosition(cell: Cell): { x: number; y: number } {
    return {
        x: ((cell.col - cell.row) * TILE_W) / 2,
        y: ((GRID - 1 - (cell.col + cell.row)) * TILE_H) / 2,
    };
}

/** 花园里的一个点落在哪一格的地面上；在格子外面时为 null */
export function cellAt(x: number, y: number): Cell | null {
    const u = x / (TILE_W / 2);
    const v = GRID - 1 - y / (TILE_H / 2);
    const col = Math.round((u + v) / 2);
    const row = Math.round((v - u) / 2);
    if (col < 0 || row < 0 || col >= GRID || row >= GRID) {
        return null;
    }
    return { col, row };
}

/** 画的先后：靠后（屏幕上方）的先画，前面的盖住后面的 */
export function drawOrder(): number[] {
    return CELLS.map((_, i) => i).sort((a, b) => {
        const ca = CELLS[a];
        const cb = CELLS[b];
        return ca.col + ca.row - (cb.col + cb.row) || ca.col - cb.col;
    });
}
