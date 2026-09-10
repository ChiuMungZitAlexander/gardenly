// Node 用：从目录读取所有 .yaml 花定义
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseFlowerCatalog, type FlowerCatalog } from './catalog.ts';

export interface LoadOptions {
  /** 给了就检查每朵花的 asset 文件是否存在 */
  assetsDir?: string;
}

export function loadFlowerCatalog(dir: string, options: LoadOptions = {}): FlowerCatalog {
  const files = readdirSync(dir)
    .filter((name) => name.endsWith('.yaml'))
    .map((name) => ({ name, text: readFileSync(join(dir, name), 'utf8') }));
  const { assetsDir } = options;
  return parseFlowerCatalog(files, assetsDir ? { assetExists: (a) => existsSync(join(assetsDir, a)) } : {});
}
