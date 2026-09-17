// 登录前后用的 HTTP 接口。用 XMLHttpRequest 而不是 fetch，因为小游戏平台只有前者。

import { Account, GameConfig, Millis } from '../game/Types';

/** 接口报的错。code 是给程序看的英文，message 是给玩家看的中文 */
export class ApiError extends Error {
    constructor(
        public code: string,
        message: string,
        public status = 0,
        /** 有的错误多带一项，比如 retry_after_ms、tries_left */
        public data: Record<string, unknown> = {},
    ) {
        super(message);
    }
}

export interface CodeSent {
    resend_after_ms: Millis;
    expires_in_ms: Millis;
}

export interface LoggedIn {
    token: string;
    expires_at: Millis;
    new_account: boolean;
    account: Account;
}

const TIMEOUT_MS = 10000;

function request<T>(method: 'GET' | 'POST', url: string, body?: unknown, token?: string): Promise<T> {
    return new Promise<T>((resolve, reject) => {
        const xhr = new XMLHttpRequest();
        xhr.open(method, url, true);
        xhr.timeout = TIMEOUT_MS;
        if (body !== undefined) {
            xhr.setRequestHeader('content-type', 'application/json');
        }
        if (token) {
            xhr.setRequestHeader('authorization', `Bearer ${token}`);
        }
        const offline = () => reject(new ApiError('network', '连不上服务器，请检查网络或服务器地址'));
        xhr.onerror = offline;
        xhr.ontimeout = offline;
        xhr.onabort = offline;
        xhr.onload = () => {
            let data: any = null;
            try {
                data = xhr.responseText ? JSON.parse(xhr.responseText) : null;
            } catch {
                data = null;
            }
            if (xhr.status >= 200 && xhr.status < 300) {
                resolve(data as T);
            } else {
                const code = (data && data.code) || 'http_' + xhr.status;
                const msg = (data && data.msg) || `服务器返回了 ${xhr.status}`;
                reject(new ApiError(code, msg, xhr.status, data || {}));
            }
        };
        xhr.send(body === undefined ? null : JSON.stringify(body));
    });
}

/** 发登录验证码 */
export function sendCode(base: string, phone: string): Promise<CodeSent> {
    return request<CodeSent>('POST', base + '/api/sms/code', { phone });
}

/** 用验证码登录；号码没有账号时自动注册 */
export function login(base: string, phone: string, code: string): Promise<LoggedIn> {
    return request<LoggedIn>('POST', base + '/api/login', { phone, code });
}

/** 退出登录，令牌作废 */
export function logout(base: string, token: string): Promise<void> {
    return request<void>('POST', base + '/api/logout', undefined, token);
}

/** 整套配置：花、全局数值、每级经验、地价 */
export function fetchConfig(base: string): Promise<GameConfig> {
    return request<GameConfig>('GET', base + '/api/config');
}
