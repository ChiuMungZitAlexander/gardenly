// 游戏的入口。场景一启动就调这里，然后整个界面都由代码搭出来（见 App.ts）。
//
// 这个文件不是挂在节点上的组件：Cocos 启动时会加载工程里所有脚本，
// 这里在加载时登记「场景启动后开始游戏」，所以不管预览的是哪个场景，游戏都会起来。

import { Camera, Canvas, Color, Director, Layers, Node, ResolutionPolicy, Scene, UITransform, Widget, director, profiler, screen, view } from 'cc';
import { DEV, EDITOR_NOT_IN_PREVIEW } from 'cc/env';
import { App } from './App';

/** 设计分辨率：竖屏 */
export const DESIGN_WIDTH = 750;
export const DESIGN_HEIGHT = 1334;

let booted: Scene | null = null;

function boot(): void {
    const scene = director.getScene();
    if (!scene || booted === scene) {
        return;
    }
    booted = scene;
    // 预览时左下角默认有一块帧率统计，会挡住按钮；要看的话点预览页上面的 Show FPS
    profiler.hideStats();
    fitScreen();
    const canvas = findOrCreateCanvas(scene);
    const app = new App(canvas);
    if (DEV) {
        // 调试用：预览时在浏览器控制台里敲 gardenly 就能看到游戏内部的状态。正式打包后没有
        (globalThis as any).gardenly = app;
    }
    // 窗口大小变了、手机转了方向：重新适配屏幕，界面按新的大小重排
    const relayout = () => {
        fitScreen();
        app.resize();
    };
    screen.on('window-resize', relayout);
    screen.on('orientation-change', relayout);
    app.start();
}

/**
 * 屏幕比设计分辨率更瘦长（手机）：宽度铺满，上下多出来的地方由界面自己排。
 * 屏幕更宽（电脑浏览器）：整个画面完整显示，两边留空。
 */
function fitScreen(): void {
    const size = screen.windowSize;
    const wide = size.width / size.height > DESIGN_WIDTH / DESIGN_HEIGHT;
    view.setDesignResolutionSize(DESIGN_WIDTH, DESIGN_HEIGHT, wide ? ResolutionPolicy.SHOW_ALL : ResolutionPolicy.FIXED_WIDTH);
}

/** 用场景里现成的 Canvas；没有就建一个带相机的 */
function findOrCreateCanvas(scene: Scene): Node {
    const existing = scene.getComponentInChildren(Canvas);
    if (existing) {
        return existing.node;
    }
    // 和编辑器里新建的 Canvas 一样：铺满屏幕，中心在屏幕正中。点击位置是按这个算的，摆歪了会点不中
    const size = view.getVisibleSize();
    const canvasNode = new Node('Canvas');
    canvasNode.layer = Layers.Enum.UI_2D;
    scene.addChild(canvasNode);
    canvasNode.setPosition(size.width / 2, size.height / 2, 0);
    canvasNode.addComponent(UITransform).setContentSize(size.width, size.height);

    const cameraNode = new Node('Camera');
    cameraNode.layer = Layers.Enum.UI_2D;
    canvasNode.addChild(cameraNode);
    cameraNode.setPosition(0, 0, 1000);
    const camera = cameraNode.addComponent(Camera);
    camera.projection = Camera.ProjectionType.ORTHO;
    camera.orthoHeight = DESIGN_HEIGHT / 2;
    camera.near = 0;
    camera.far = 2000;
    camera.priority = 1 << 30;
    camera.visibility = Layers.Enum.UI_2D | Layers.Enum.UI_3D;
    camera.clearFlags = Camera.ClearFlag.SOLID_COLOR;
    camera.clearColor = new Color(0, 0, 0, 255);

    const canvas = canvasNode.addComponent(Canvas);
    canvas.cameraComponent = camera;
    canvas.alignCanvasWithScreen = true;
    // 窗口大小变了以后继续贴着屏幕四边
    const widget = canvasNode.addComponent(Widget);
    widget.isAlignTop = widget.isAlignBottom = widget.isAlignLeft = widget.isAlignRight = true;
    widget.top = widget.bottom = widget.left = widget.right = 0;
    widget.alignMode = Widget.AlignMode.ON_WINDOW_RESIZE;
    return canvasNode;
}

// 在编辑器里摆场景的时候不启动游戏，只在预览和正式运行时启动
if (!EDITOR_NOT_IN_PREVIEW) {
    director.on(Director.EVENT_AFTER_SCENE_LAUNCH, boot);
}
