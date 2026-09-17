// 客户端版本和能连的服务器。改服务器地址只改这个文件。

/** 客户端版本，连游戏时带给服务端；低于服务端要求的最低版本就连不上 */
export const CLIENT_VERSION = '0.1.0';

export interface ServerEntry {
    /** 存在本机、用来记住上次选了哪个 */
    id: string;
    /** 登录页上显示的名字 */
    name: string;
    /** HTTP 地址，不带结尾的斜杠；WebSocket 地址由它换算 */
    url: string;
}

/** 登录页上能选的服务器，第一个是默认的 */
export const SERVERS: ServerEntry[] = [
    { id: 'local', name: '本地', url: 'http://localhost:8080' },
    { id: 'online', name: '线上', url: 'https://gardenly-dev.up.railway.app' },
];

/** http://… → ws://…/ws，https://… → wss://…/ws */
export function wsUrl(server: ServerEntry): string {
    return server.url.replace(/^http/, 'ws') + '/ws';
}
