// 整个游戏的流程：登录 → 拿配置 → 连游戏 → 花园。各个界面要做事都回到这里，由这里发给服务端。

import { Node, UITransform, sys, view } from 'cc';
import { drawBackground, drawGrass, drawTree } from './art/SceneArt';
import { CLIENT_VERSION, SERVERS, ServerEntry, wsUrl } from './env/Env';
import { Game, formatNumber } from './game/Game';
import { Arrangement, HarvestResult, Millis, PlayerState, Push, Reply, Reward } from './game/Types';
import { GameSocket } from './net/GameSocket';
import { ApiError, LoggedIn, fetchConfig, logout } from './net/Http';
import { C, TextButton, blocker, box, floatUp, paint, panel, shape, text } from './ui/Kit';
import { Popup, Ticker, Toasts, confirm } from './ui/Popup';
import { GardenView } from './views/GardenView';
import { LoginView } from './views/LoginView';
import { HUD_HEIGHT, Hud, NAV_HEIGHT, NavBar, ORDERS_HEIGHT, OrdersBar } from './views/MainView';
import { Panel, PanelHost } from './views/PanelKit';
import { DevPanel, LevelPanel, MePanel, SeedPanel, WarehousePanel, harvestText } from './views/Panels';
import { ArrangePanel, MarketPanel } from './views/VasePanels';

/** 存在本机的几样东西 */
const KEY_SERVER = 'gardenly.server';
const KEY_PHONE = 'gardenly.phone';
const KEY_TOKEN = 'gardenly.token';
const KEY_SEED = 'gardenly.seed';

/** 多久没发过操作就发一个 sync，顺便确认连接还活着 */
const KEEPALIVE_MS = 20000;

export class App implements PanelHost {
    readonly game = new Game();

    // PanelHost：弹窗放在哪、屏幕多大
    layer!: Node;
    w = 750;
    h = 1334;

    private root: Node;
    private background!: Node;
    private screen!: Node;
    private overlayLayer!: Node;
    private toasts!: Toasts;

    private login: LoginView | null = null;
    private garden: GardenView | null = null;
    private hud: Hud | null = null;
    private orders: OrdersBar | null = null;
    private nav: NavBar | null = null;
    private panel: Panel | null = null;
    private overlay: Node | null = null;
    /** 遮罩上现在显示的内容；窗口大小变了要照样再显示一遍 */
    private overlayArgs: [string, string | undefined, (() => void) | undefined] | null = null;

    private server: ServerEntry | null = null;
    private token = '';
    private socket: GameSocket | null = null;
    /** 进了花园没有（收到过 hello） */
    private inGame = false;
    private devTools = false;
    /** 断线后第几次重连 */
    private retries = 0;
    /** 服务端断开前说的原因 */
    private closeNotice = '';
    private lastCallAt = 0;

    /** 现在选的种子 */
    private seed: string | null = null;
    private shovel = false;

    private sinceRefresh = 0;
    private sinceSecond = 0;

    constructor(canvas: Node) {
        this.root = box(canvas, 'App');
        this.root.addComponent(Ticker).onTick = (dt) => this.update(dt);
        this.game.onChange(() => this.refresh());
    }

    start(): void {
        this.seed = sys.localStorage.getItem(KEY_SEED) || null;
        this.token = sys.localStorage.getItem(KEY_TOKEN) || '';
        this.server = SERVERS.find((s) => s.id === sys.localStorage.getItem(KEY_SERVER)) || null;
        this.rebuild();
        if (this.token && this.server) {
            this.enter();
        } else {
            this.showLogin();
        }
    }

    /** 窗口大小变了：整个界面按新的大小重搭一遍 */
    resize(): void {
        const size = view.getVisibleSize();
        if (size.width === this.w && size.height === this.h) {
            return;
        }
        const hadLogin = !!this.login;
        const overlay = this.overlayArgs;
        this.rebuild();
        if (this.inGame) {
            this.buildMain();
        } else if (hadLogin) {
            this.showLogin();
        }
        if (overlay) {
            this.showOverlay(overlay[0], overlay[1], overlay[2]);
        }
    }

    /** 清空重建几个层：背景、当前界面、弹窗、提示、最上面的遮罩 */
    private rebuild(): void {
        const size = view.getVisibleSize();
        this.w = size.width;
        this.h = size.height;
        const { w, h } = this;
        this.root.getComponent(UITransform)!.setContentSize(w, h);
        this.root.destroyAllChildren();
        this.login = null;
        this.garden = null;
        this.hud = null;
        this.orders = null;
        this.nav = null;
        this.panel = null;
        this.overlay = null;

        this.background = box(this.root, 'background');
        const horizon = h / 2 - HUD_HEIGHT - 110;
        paint(this.background, (pen) => drawBackground(pen, w, h, horizon));
        shape(this.background, 'tree', -310, horizon - 56, (pen) => drawTree(pen, 1.1));
        shape(this.background, 'tree', -205, horizon - 36, (pen) => drawTree(pen, 0.8, true));
        shape(this.background, 'tree', 305, horizon - 64, (pen) => drawTree(pen, 1.2, true));
        shape(this.background, 'tree', 195, horizon - 30, (pen) => drawTree(pen, 0.75));
        shape(this.background, 'grass', -330, -h / 2 + 430, (pen) => drawGrass(pen, 1.2));
        shape(this.background, 'grass', 325, -h / 2 + 470, (pen) => drawGrass(pen, 1));

        this.screen = box(this.root, 'screen', 0, 0, w, h);
        this.layer = box(this.root, 'popups', 0, 0, w, h);
        const toastLayer = box(this.root, 'toasts', 0, 0, w, h);
        this.toasts = new Toasts(toastLayer, () => h / 2 - HUD_HEIGHT - 60);
        this.overlayLayer = box(this.root, 'overlay', 0, 0, w, h);
        // 窗口比游戏画面宽的时候（电脑浏览器），两边多出来的地方用黑幕盖住，不然背景会画到外面去
        shape(this.root, 'curtains', 0, 0, (pen) => {
            pen.rect(-w / 2 - 3000, -h / 2, 3000, h);
            pen.rect(w / 2, -h / 2, 3000, h);
            pen.fill('#000000');
        });
    }

    // ───────────── 登录 ─────────────

    private showLogin(notice = ''): void {
        this.dropSocket();
        this.inGame = false;
        this.retries = 0;
        this.hideOverlay();
        this.closePanel();
        this.screen.destroyAllChildren();
        this.garden = null;
        this.hud = null;
        this.orders = null;
        this.nav = null;
        this.login = new LoginView(
            this.screen,
            this.w,
            this.h,
            {
                lastServerId: () => sys.localStorage.getItem(KEY_SERVER) || SERVERS[0].id,
                lastPhone: () => sys.localStorage.getItem(KEY_PHONE) || '',
                onLoggedIn: (server, phone, result) => this.onLoggedIn(server, phone, result),
            },
            notice,
        );
    }

    private onLoggedIn(server: ServerEntry, phone: string, result: LoggedIn): void {
        this.server = server;
        this.token = result.token;
        this.game.account = result.account;
        sys.localStorage.setItem(KEY_SERVER, server.id);
        sys.localStorage.setItem(KEY_PHONE, phone);
        sys.localStorage.setItem(KEY_TOKEN, result.token);
        this.enter();
    }

    private forgetToken(): void {
        this.token = '';
        sys.localStorage.removeItem(KEY_TOKEN);
    }

    private async doLogout(): Promise<void> {
        const server = this.server;
        const token = this.token;
        this.forgetToken();
        this.game.clear();
        this.showLogin();
        if (server && token) {
            try {
                await logout(server.url, token);
            } catch {
                // 退出失败也没关系，本机的令牌已经丢了
            }
        }
    }

    // ───────────── 进游戏、断线重连 ─────────────

    /** 拿配置，然后连游戏 */
    private async enter(): Promise<void> {
        const server = this.server;
        if (!server) {
            this.showLogin();
            return;
        }
        if (!this.inGame) {
            this.showOverlay('正在进入花园……');
        }
        try {
            this.game.setConfig(await fetchConfig(server.url));
        } catch (e) {
            if (this.server !== server) {
                return;
            }
            this.reconnectSoon((e as ApiError).message || '拿不到游戏配置');
            return;
        }
        if (this.server === server && this.token) {
            this.connect();
        }
    }

    private connect(): void {
        const server = this.server;
        if (!server) {
            return;
        }
        this.dropSocket();
        this.closeNotice = '';
        const socket = new GameSocket({
            onState: (state, serverNow) => this.onState(state, serverNow),
            onPush: (push) => this.onPush(push),
            onClose: (code) => {
                if (this.socket === socket) {
                    this.socket = null;
                    this.onClose(code);
                }
            },
        });
        this.socket = socket;
        socket.connect(wsUrl(server), this.token, CLIENT_VERSION);
    }

    private dropSocket(): void {
        if (this.socket) {
            const s = this.socket;
            this.socket = null;
            s.close();
        }
        this.retryToken++;
    }

    /** 每次重新安排重试都换一个号，旧的定时器到点后发现号不对就不动 */
    private retryToken = 0;

    private retryLater(ms: number): void {
        const token = ++this.retryToken;
        setTimeout(() => {
            if (token === this.retryToken && this.root.isValid) {
                this.enter();
            }
        }, ms);
    }

    private onState(state: PlayerState, serverNow: Millis): void {
        const before = this.game.state ? this.game.state.level : 0;
        this.game.applyState(state, serverNow);
        if (this.inGame && before > 0 && state.level > before) {
            this.toast(`升到 ${state.level} 级了！`);
        }
    }

    private onPush(push: Push): void {
        if (push.push === 'hello') {
            if (push.account) {
                this.game.account = push.account;
            }
            this.retries = 0;
            this.lastCallAt = Date.now();
            this.hideOverlay();
            if (!this.inGame) {
                this.inGame = true;
                this.buildMain();
            } else {
                this.refresh();
            }
            const config = this.game.config;
            if (config && push.config_version !== undefined && push.config_version !== config.version) {
                this.reloadConfig();
            }
            this.probeDevTools();
        } else if (push.push === 'order_arrived') {
            this.toast('来新订单了');
        } else if (push.push === 'market_sold') {
            this.toast('市场上有一组花艺卖出了，去收金币吧');
            this.refresh();
        } else if (push.push === 'config_changed') {
            this.reloadConfig();
        } else if (push.push === 'kicked' || push.push === 'update_required') {
            this.closeNotice = push.msg || '';
        }
    }

    private async reloadConfig(): Promise<void> {
        const server = this.server;
        if (!server) {
            return;
        }
        try {
            this.game.setConfig(await fetchConfig(server.url));
        } catch {
            // 下次连上时还会再比一次版本
        }
    }

    /** 服务端开没开开发工具：发一个不合规定的快进（0 毫秒），看它怎么拒绝 */
    private async probeDevTools(): Promise<void> {
        const socket = this.socket;
        if (!socket) {
            return;
        }
        const reply = await socket.call('dev_advance', { ms: 0 });
        this.devTools = reply.code === 'bad_request';
        if (this.hud) {
            this.hud.setDevTools(this.devTools);
        }
    }

    private onClose(code: number): void {
        const notice = this.closeNotice;
        this.closeNotice = '';
        if (code === 4401) {
            this.forgetToken();
            this.showLogin(notice || '登录已失效，请重新登录');
        } else if (code === 4409) {
            this.forgetToken();
            this.showLogin(notice || '账号在别处登录了');
        } else if (code === 4426) {
            this.showOverlay(notice || '游戏有新版本，请更新后再进', '刷新', () => {
                const page = (globalThis as any).location;
                if (page && page.reload) {
                    page.reload();
                }
            });
        } else if (code === 4400) {
            this.showOverlay(notice || '客户端和服务器对不上，请更新后再进');
        } else {
            // 网络断了、服务器重启、太久没动静……都重连
            this.reconnectSoon(code === 4503 ? notice || '服务器还没准备好' : '连接断开了');
        }
    }

    /** 过一会儿重新进游戏：越试间隔越长，最长 8 秒。在登录后第一次就连不上、或者试了几次还不行时，给一个回登录页的按钮 */
    private reconnectSoon(reason: string): void {
        this.retries += 1;
        const wait = Math.min(8000, 1000 * Math.pow(2, this.retries - 1));
        const stuck = !this.inGame || this.retries >= 3;
        this.showOverlay(`${reason}\n正在重连……`, stuck ? '回登录页' : undefined, stuck ? () => this.showLogin() : undefined);
        this.retryLater(wait);
    }

    // ───────────── 花园 ─────────────

    private buildMain(): void {
        const { w, h } = this;
        this.closePanel();
        this.screen.destroyAllChildren();
        this.login = null;
        const top = h / 2 - HUD_HEIGHT;
        const bottom = -h / 2 + NAV_HEIGHT + ORDERS_HEIGHT;
        this.garden = new GardenView(this.screen, this.game, { onPlotTap: (i) => this.onPlotTap(i) });
        this.garden.node.setPosition(0, (top + bottom) / 2 - 30, 0);
        this.hud = new Hud(this.screen, w, this.game, {
            onOpenMe: () => this.openMe(),
            onOpenDev: () => this.openPanel(new DevPanel(this)),
        });
        this.hud.node.setPosition(0, h / 2 - HUD_HEIGHT / 2, 0);
        this.hud.setDevTools(this.devTools);
        this.orders = new OrdersBar(this.screen, w, this.game, {
            onOrderComplete: (slot) => this.completeOrder(slot),
            onOrderReject: (slot) => this.rejectOrder(slot),
            onOrderItem: (arrangement) => this.openArrange(arrangement),
        });
        this.orders.node.setPosition(0, -h / 2 + NAV_HEIGHT + ORDERS_HEIGHT / 2, 0);
        this.nav = new NavBar(this.screen, w, {
            onOpenSeeds: () => this.openSeeds(-1),
            onOpenWarehouse: () => this.openPanel(new WarehousePanel(this)),
            onOpenArrange: () => this.openArrange(),
            onOpenMarket: () => this.openPanel(new MarketPanel(this)),
            onOpenLevels: () => this.openPanel(new LevelPanel(this)),
            onToggleShovel: () => this.toggleShovel(),
        });
        this.nav.node.setPosition(0, -h / 2 + NAV_HEIGHT / 2, 0);
        this.nav.setShovel(this.shovel);
        this.refresh();
    }

    /** 状态变了：各个界面按最新的状态重画 */
    private refresh(): void {
        if (!this.inGame || !this.game.state) {
            return;
        }
        // 选着的种子不能种了（比如花下架了）就清掉
        if (this.seed && this.game.flowerStatus(this.seed).kind !== 'ok') {
            this.seed = null;
        }
        if (this.garden) {
            this.garden.refresh();
        }
        if (this.hud) {
            this.hud.refresh();
        }
        if (this.orders) {
            this.orders.refresh();
        }
        if (this.nav) {
            const f = this.seed ? this.game.flower(this.seed) : undefined;
            this.nav.setSeed(f ? f.id : null, f ? f.name : '');
            this.nav.setMarketDot(this.game.soldCount() > 0);
        }
        if (this.panel) {
            this.panel.refresh();
        }
    }

    private update(dt: number): void {
        if (this.garden) {
            this.garden.animate(dt);
        }
        this.sinceRefresh += dt;
        if (this.sinceRefresh >= 0.25) {
            this.sinceRefresh = 0;
            if (this.garden && this.inGame) {
                this.garden.refresh();
            }
        }
        this.sinceSecond += dt;
        if (this.sinceSecond >= 1) {
            this.sinceSecond = 0;
            this.everySecond();
        }
    }

    private everySecond(): void {
        if (this.login) {
            this.login.tick();
        }
        if (!this.inGame) {
            return;
        }
        if (this.hud) {
            this.hud.tick();
        }
        if (this.orders) {
            this.orders.tick();
        }
        if (this.nav) {
            this.nav.setMarketDot(this.game.soldCount() > 0);
        }
        if (this.panel && this.panel.tick) {
            this.panel.tick();
        }
        const socket = this.socket;
        const state = this.game.state;
        if (!socket || !socket.isOpen || !state) {
            return;
        }
        const idle = Date.now() - this.lastCallAt;
        // 订单位冷却完了，新订单却没推过来：自己要一次
        const now = this.game.now();
        const overdue = state.orders.some((o) => o.state === 'cooling' && o.ready_at + 2000 < now);
        if (idle > KEEPALIVE_MS || (overdue && idle > 3000)) {
            this.call('sync', {}, true);
        }
    }

    // ───────────── PanelHost ─────────────

    /** 发一个操作。被拒绝时提示玩家（quiet 为 true 时不提示） */
    async call<T = unknown>(op: string, params: Record<string, unknown> = {}, quiet = false): Promise<Reply<T>> {
        const socket = this.socket;
        if (!socket) {
            return { ok: false, code: 'disconnected', msg: '连接断开了，正在重连' };
        }
        this.lastCallAt = Date.now();
        const reply = await socket.call<T>(op, params);
        if (!reply.ok && !quiet && reply.code !== 'disconnected') {
            this.toast(reply.msg || '操作失败');
        }
        return reply;
    }

    toast(message: string): void {
        this.toasts.show(message);
    }

    openArrange(want?: Arrangement): void {
        this.openPanel(new ArrangePanel(this, want));
    }

    // ───────────── 点地块 ─────────────

    private onPlotTap(index: number): void {
        const state = this.game.state;
        if (!state || !this.garden) {
            return;
        }
        if (index > state.plots.length) {
            this.toast('先开垦带加号的那块地');
            return;
        }
        if (index === state.plots.length) {
            this.buyPlot();
            return;
        }
        const v = this.game.plotView(index);
        this.garden.pulse(index);
        if (this.shovel) {
            if (v.stage === 'planted') {
                this.call('clear', { plot: index });
            } else {
                this.toast(v.stage === 'empty' ? '这块地是空的' : '浇过水的花不能铲');
            }
            return;
        }
        if (v.stage === 'empty') {
            this.plantAt(index);
        } else if (v.stage === 'planted') {
            this.call('water', { plot: index });
        } else if (v.stage === 'growing') {
            this.garden.showCountdown(index);
        } else {
            this.harvest(index, v.flowerId);
        }
    }

    private plantAt(index: number): void {
        if (this.seed && this.game.flowerStatus(this.seed).kind === 'ok') {
            this.call('plant', { plot: index, flower_id: this.seed });
        } else {
            this.openSeeds(index);
        }
    }

    private async harvest(index: number, flowerId: string): Promise<void> {
        const reply = await this.call<HarvestResult>('harvest', { plot: index });
        if (reply.ok && reply.result && this.garden && this.garden.node.isValid) {
            const p = this.garden.plotPosition(index);
            const label = text(this.garden.node, harvestText(this.game, flowerId, reply.result), p.x, p.y + 60, {
                size: 26,
                bold: true,
                color: C.white,
                outline: C.greenDark,
                outlineWidth: 4,
            });
            floatUp(label.node);
        }
    }

    private buyPlot(): void {
        const state = this.game.state;
        if (!state || !state.next_plot) {
            return;
        }
        const { number, cost } = state.next_plot;
        if (state.coins < cost) {
            this.toast(`开垦第 ${number} 块地要 ${formatNumber(cost)} 金币，还差 ${formatNumber(cost - state.coins)}`);
            return;
        }
        this.openPopup(
            confirm(this, `开垦第 ${number} 块地`, `花 ${formatNumber(cost)} 金币开垦一块新地。`, '开垦', () => {
                this.call('buy_plot');
            }),
        );
    }

    // ───────────── 订单 ─────────────

    private async completeOrder(slot: number): Promise<void> {
        const reply = await this.call<Reward>('order_complete', { slot });
        if (reply.ok && reply.result) {
            this.toast(`订单完成：金币 +${formatNumber(reply.result.coins)}  花币 +${formatNumber(reply.result.flower_coins)}`);
        }
    }

    private rejectOrder(slot: number): void {
        const seconds = this.game.config ? this.game.config.rules.order_cooldown_seconds : 10;
        this.openPopup(
            confirm(this, '不要这张订单', `拒绝以后，${seconds} 秒后会来一张新的订单。`, '拒绝', () => {
                this.call('order_reject', { slot });
            }),
        );
    }

    // ───────────── 弹窗 ─────────────

    /** 打开选种子的弹窗。plot 不是 -1 时，选完直接种到那块地上 */
    private openSeeds(plot: number): void {
        this.openPanel(
            new SeedPanel(this, this.seed, (flowerId) => {
                this.seed = flowerId;
                sys.localStorage.setItem(KEY_SEED, flowerId);
                if (this.shovel) {
                    this.toggleShovel();
                }
                this.refresh();
                if (plot >= 0) {
                    this.call('plant', { plot, flower_id: flowerId });
                } else {
                    this.toast('选好了，点空地播种');
                }
            }),
        );
    }

    private openMe(): void {
        this.openPanel(
            new MePanel(this, {
                serverName: this.server ? this.server.name : '',
                clientVersion: CLIENT_VERSION,
                onLogout: () => this.doLogout(),
            }),
        );
    }

    private toggleShovel(): void {
        this.shovel = !this.shovel;
        if (this.nav) {
            this.nav.setShovel(this.shovel);
        }
        if (this.shovel) {
            this.toast('铲除模式：点没浇水的地铲掉种子，再点一次按钮退出');
        }
    }

    private openPanel(panelView: Panel): void {
        const old = this.panel;
        this.panel = panelView;
        if (old && old !== panelView) {
            old.popup.close();
        }
        panelView.popup.onClosed = () => {
            if (this.panel === panelView) {
                this.panel = null;
            }
        };
    }

    /** 确认框之类不用跟着状态刷新的弹窗 */
    private openPopup(_popup: Popup): void {
        // 现在什么都不用做：弹窗自己盖在最上面，关掉就没了
    }

    private closePanel(): void {
        if (this.panel) {
            const p = this.panel;
            this.panel = null;
            p.popup.close();
        }
        if (this.layer && this.layer.isValid) {
            this.layer.destroyAllChildren();
        }
    }

    // ───────────── 最上面的遮罩（连接中、断线、要更新） ─────────────

    private showOverlay(message: string, buttonText?: string, onButton?: () => void): void {
        this.hideOverlay();
        this.overlayArgs = [message, buttonText, onButton];
        const { w, h } = this;
        const n = box(this.overlayLayer, 'overlay', 0, 0, w, h);
        blocker(n, w, h, 0.45);
        const card = panel(n, 0, 0, 560, buttonText ? 320 : 220);
        text(card, message, 0, buttonText ? 50 : 0, { size: 30, wrap: 480 });
        if (buttonText && onButton) {
            new TextButton(card, buttonText, 0, -90, 260, 84, 'green', onButton);
        }
        this.overlay = n;
    }

    private hideOverlay(): void {
        if (this.overlay && this.overlay.isValid) {
            this.overlay.destroy();
        }
        this.overlay = null;
        this.overlayArgs = null;
    }
}
