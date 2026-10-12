// 正式图片放在 client/assets/resources/art/ 下，按不带扩展名的相对路径读取。
// 有图的地方用图，没图的地方还是用代码画（art/ 里别的文件），所以图可以一张一张地补。

import { ImageAsset, SpriteFrame, Texture2D, resources } from 'cc';

const frames = new Map<string, SpriteFrame>();

function makeFrame(name: string, image: ImageAsset): SpriteFrame {
    // 满园时 256 像素的花丛在手机上只有约 40 像素宽，用多级纹理减少花瓣和花蕊的锯齿。
    // 只处理这组方图，其他小图仍可交给 Cocos 的动态图集。
    if (!name.endsWith('_ripe')) {
        return SpriteFrame.createWithImage(image);
    }
    const texture = new Texture2D();
    texture.setMipFilter(Texture2D.Filter.LINEAR);
    texture.setWrapMode(Texture2D.WrapMode.CLAMP_TO_EDGE, Texture2D.WrapMode.CLAMP_TO_EDGE);
    texture.image = image;
    const frame = new SpriteFrame();
    frame.texture = texture;
    frame.packable = false;
    return frame;
}

/** 进游戏前调一次：把 resources/art/ 下所有的图读进来。一张都没有、或者有的读不到，也照常往下走 */
export function loadArt(progress?: (percent: number) => void): Promise<void> {
    return new Promise<void>((resolve) => {
        const infos = resources ? resources.getDirWithPath('art', ImageAsset) : [];
        let left = infos.length;
        if (left === 0) {
            resolve();
            return;
        }
        for (const info of infos) {
            resources.load(info.path, ImageAsset, (err, image) => {
                if (!err && image) {
                    // 路径是 'art/flowers/daisy_white_ripe'，名字里不带开头的 'art/'
                    const name = info.path.slice(4);
                    frames.set(name, makeFrame(name, image));
                }
                left--;
                progress?.(Math.floor((1 - left / infos.length) * 100));
                if (left === 0) {
                    resolve();
                }
            });
        }
    });
}

/** 一张图，比如 art('flowers/daisy_white_ripe')。还没有这张图就是 null，调用的地方自己用代码画 */
export function art(name: string): SpriteFrame | null {
    return frames.get(name) || null;
}
