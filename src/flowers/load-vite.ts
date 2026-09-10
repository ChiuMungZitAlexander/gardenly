// 网页用：Vite 在构建时把 content/flowers/*.yaml 的原文打包进来。
// 开发时增删改 YAML，页面会自动刷新，新花马上出现。
import { parseFlowerCatalog, type FlowerCatalog } from './catalog.ts';

const raw = import.meta.glob<string>('/content/flowers/*.yaml', { query: '?raw', import: 'default', eager: true });

export function loadBundledCatalog(): FlowerCatalog {
  return parseFlowerCatalog(
    Object.entries(raw).map(([path, text]) => ({ name: path.split('/').pop()!, text })),
  );
}
