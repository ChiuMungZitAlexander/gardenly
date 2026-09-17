// 和服务端的 WebSocket 连接：发操作、等回复、收推送。协议见 README「游戏连接」。
// 这里不管重连，断了就告诉上层（App）；也从不自动重发没收到回复的操作，免得重复扣钱。

import { Millis, PlayerState, Push, Reply } from '../game/Types';

export interface SocketHandlers {
    /** 任何带状态的消息（回复或推送）到了，先调这个，再处理回复和推送 */
    onState(state: PlayerState, serverNow: Millis): void;
    /** 服务端主动推的消息 */
    onPush(push: Push): void;
    /** 连接断了。code 是关闭码（4401 令牌无效、4409 被挤下线……），连不上时是 1006 */
    onClose(code: number, reason: string): void;
}

/** 多久没等到回复就当连接坏了 */
const REPLY_TIMEOUT_MS = 10000;

interface Waiting {
    resolve: (reply: Reply<any>) => void;
    timer: ReturnType<typeof setTimeout>;
}

export class GameSocket {
    private ws: WebSocket | null = null;
    private nextId = 1;
    private waiting = new Map<number, Waiting>();
    private closed = false;

    constructor(private handlers: SocketHandlers) {}

    /** 连上去；之后服务端会先推一条 hello */
    connect(url: string, token: string, clientVersion: string): void {
        const full = `${url}?token=${encodeURIComponent(token)}&client_version=${encodeURIComponent(clientVersion)}`;
        let ws: WebSocket;
        try {
            ws = new WebSocket(full);
        } catch {
            // 地址不对之类的；下一帧再报，让调用的人先拿到这个对象
            setTimeout(() => this.finish(1006, ''), 0);
            return;
        }
        this.ws = ws;
        ws.onmessage = (e: MessageEvent) => {
            if (this.ws === ws && typeof e.data === 'string') {
                this.receive(e.data);
            }
        };
        ws.onclose = (e: CloseEvent) => {
            if (this.ws === ws) {
                this.finish(e.code || 1006, e.reason || '');
            }
        };
        // 出错之后浏览器还会再发 close，这里不用处理
        ws.onerror = () => {};
    }

    /** 现在能不能发操作 */
    get isOpen(): boolean {
        return !!this.ws && this.ws.readyState === 1;
    }

    /**
     * 发一个操作，等服务端回复。不会抛错：连接断了、超时都当成 ok 为 false 的回复。
     * 回复里的最新状态已经先通过 onState 交出去了。
     */
    call<T = unknown>(op: string, params: Record<string, unknown> = {}): Promise<Reply<T>> {
        return new Promise<Reply<T>>((resolve) => {
            const ws = this.ws;
            if (!ws || ws.readyState !== 1) {
                resolve({ ok: false, code: 'disconnected', msg: '连接断开了，正在重连' });
                return;
            }
            const id = this.nextId++;
            const timer = setTimeout(() => {
                this.waiting.delete(id);
                resolve({ ok: false, code: 'timeout', msg: '服务器没有回应' });
                // 连接多半已经坏了，关掉让上层重连
                this.drop();
            }, REPLY_TIMEOUT_MS);
            this.waiting.set(id, { resolve, timer });
            ws.send(JSON.stringify({ id, op, ...params }));
        });
    }

    /** 主动关掉，不再通知 onClose */
    close(): void {
        this.closed = true;
        const ws = this.ws;
        this.ws = null;
        this.failAll();
        if (ws) {
            ws.onmessage = null;
            ws.onclose = null;
            try {
                ws.close();
            } catch {
                // 已经关了
            }
        }
    }

    private receive(text: string): void {
        let msg: any;
        try {
            msg = JSON.parse(text);
        } catch {
            return;
        }
        if (!msg || typeof msg !== 'object') {
            return;
        }
        if (msg.state && typeof msg.server_now === 'number') {
            this.handlers.onState(msg.state as PlayerState, msg.server_now);
        }
        if (typeof msg.push === 'string') {
            this.handlers.onPush(msg as Push);
            return;
        }
        const waiting = this.waiting.get(msg.re);
        if (waiting) {
            this.waiting.delete(msg.re);
            clearTimeout(waiting.timer);
            waiting.resolve({ ok: !!msg.ok, result: msg.result, code: msg.code, msg: msg.msg });
        }
    }

    /** 连接坏了：自己关掉，并且当成断线通知上层 */
    private drop(): void {
        const ws = this.ws;
        if (!ws) {
            return;
        }
        ws.onmessage = null;
        ws.onclose = null;
        try {
            ws.close();
        } catch {
            // 已经关了
        }
        this.finish(1006, '');
    }

    private finish(code: number, reason: string): void {
        this.ws = null;
        this.failAll();
        if (!this.closed) {
            this.closed = true;
            this.handlers.onClose(code, reason);
        }
    }

    private failAll(): void {
        const all = Array.from(this.waiting.values());
        this.waiting.clear();
        for (const w of all) {
            clearTimeout(w.timer);
            w.resolve({ ok: false, code: 'disconnected', msg: '连接断开了，正在重连' });
        }
    }
}
