// 登录页：选服务器，手机号加短信验证码登录。
// 输入用画在游戏里的数字键盘（电脑上也可以直接敲键盘），不用网页输入框，
// 这样网页、小游戏、原生都是同一套。

import { EventKeyboard, Input, KeyCode, Label, Node, input } from 'cc';
import { art } from '../art/Sprites';
import { SERVERS, ServerEntry } from '../env/Env';
import { ApiError, LoggedIn, login, sendCode } from '../net/Http';
import { C, TextButton, box, clickable, color, paint, panel, picture, text } from '../ui/Kit';

type Field = 'phone' | 'code';

export interface LoginHost {
    /** 上次用的服务器和手机号 */
    lastServerId(): string;
    lastPhone(): string;
    /** 登录成功 */
    onLoggedIn(server: ServerEntry, phone: string, result: LoggedIn): void;
}

const KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '+', '0', '<'];

export class LoginView {
    readonly node: Node;
    private server: ServerEntry;
    private phone: string;
    private code = '';
    private focus: Field = 'phone';
    private busy = false;
    /** 多少秒后才能再发验证码 */
    private resendIn = 0;

    private serverButtons: TextButton[] = [];
    private phoneBox!: Node;
    private codeBox!: Node;
    private phoneLabel!: Label;
    private codeLabel!: Label;
    private message!: Label;
    private codeButton!: TextButton;

    constructor(
        parent: Node,
        w: number,
        h: number,
        private host: LoginHost,
        notice = '',
    ) {
        this.node = box(parent, 'login', 0, 0, w, h);
        this.server = SERVERS.find((s) => s.id === host.lastServerId()) || SERVERS[0];
        this.phone = host.lastPhone() || '+';
        this.build(h);
        this.setMessage(notice, true);
        this.render();
        input.on(Input.EventType.KEY_DOWN, this.onKey, this);
        this.node.on(Node.EventType.NODE_DESTROYED, () => input.off(Input.EventType.KEY_DOWN, this.onKey, this));
    }

    /** 每秒调一次：重发验证码的倒计时 */
    tick(): void {
        if (this.resendIn > 0) {
            this.resendIn -= 1;
            this.render();
        }
    }

    private build(h: number): void {
        const top = h / 2;
        const title = art('ui/title');
        const margin = (h - 1334) / 3;
        if (title) {
            picture(this.node, 'title', 0, top - 146 - margin, title, 600, 240);
        } else {
            text(this.node, '梦幻花园', 0, top - 146 - margin, { size: 84, bold: true, color: C.cream, outline: C.greenDark, outlineWidth: 8 });
        }
        const card = panel(this.node, 0, top - 550 - 2 * margin, 660, 520);
        // 服务器
        text(card, '服务器', -290, 200, { size: 26, color: C.inkSoft, align: 'left' });
        SERVERS.forEach((s, i) => {
            const b = new TextButton(card, s.name, -90 + i * 180, 200, 160, 64, 'plain', () => {
                this.server = s;
                this.render();
            }, 26);
            this.serverButtons.push(b);
        });
        // 手机号
        this.phoneBox = box(card, 'phone', 0, 100, 600, 88);
        clickable(this.phoneBox, () => this.setFocus('phone')).zoomScale = 1;
        this.phoneLabel = text(this.phoneBox, '', -276, 0, { size: 34, align: 'left' });
        // 验证码
        this.codeBox = box(card, 'code', -120, -10, 360, 88);
        clickable(this.codeBox, () => this.setFocus('code')).zoomScale = 1;
        this.codeLabel = text(this.codeBox, '', -156, 0, { size: 34, align: 'left' });
        this.codeButton = new TextButton(card, '获取验证码', 190, -10, 220, 84, 'orange', () => this.requestCode(), 28);
        // 提示
        this.message = text(card, '', 0, -92, { size: 24, color: C.red, wrap: 600 });
        new TextButton(card, '登录', 0, -190, 600, 96, 'green', () => this.submit(), 36);

        // 数字键盘
        const keyW = 212;
        const keyH = 90;
        const padTop = -h / 2 + 4 * (keyH + 12) + 32;
        KEYS.forEach((key, i) => {
            const x = ((i % 3) - 1) * (keyW + 12);
            const y = padTop - keyH / 2 - Math.floor(i / 3) * (keyH + 12);
            new TextButton(this.node, key === '<' ? '删除' : key, x, y, keyW, keyH, 'plain', () => this.press(key), key === '<' ? 32 : 38);
        });
    }

    private setFocus(field: Field): void {
        this.focus = field;
        this.render();
    }

    private press(key: string): void {
        if (this.busy) {
            return;
        }
        if (this.focus === 'phone') {
            if (key === '<') {
                this.phone = this.phone.slice(0, -1);
            } else if (key === '+') {
                if (this.phone.length === 0) {
                    this.phone = '+';
                }
            } else if (this.phone.length < 18) {
                this.phone += key;
            }
        } else if (key === '<') {
            this.code = this.code.slice(0, -1);
        } else if (key !== '+' && this.code.length < 6) {
            this.code += key;
        }
        this.render();
    }

    private onKey(e: EventKeyboard): void {
        const k = e.keyCode;
        if (k >= KeyCode.DIGIT_0 && k <= KeyCode.DIGIT_9) {
            this.press(String(k - KeyCode.DIGIT_0));
        } else if (k >= KeyCode.NUM_0 && k <= KeyCode.NUM_9) {
            this.press(String(k - KeyCode.NUM_0));
        } else if (k === KeyCode.BACKSPACE) {
            this.press('<');
        } else if (k === KeyCode.EQUAL || k === KeyCode.NUM_PLUS) {
            this.press('+');
        } else if (k === KeyCode.TAB) {
            this.setFocus(this.focus === 'phone' ? 'code' : 'phone');
        } else if (k === KeyCode.ENTER || k === KeyCode.NUM_ENTER) {
            if (this.focus === 'phone' && this.code.length === 0) {
                this.requestCode();
            } else {
                this.submit();
            }
        }
    }

    private async requestCode(): Promise<void> {
        if (this.busy || this.resendIn > 0) {
            return;
        }
        if (this.phone.length < 6) {
            this.setMessage('先填手机号，要带国家码，比如 +852 9123 4567', true);
            return;
        }
        this.busy = true;
        this.setMessage('正在发送……', false);
        try {
            const sent = await sendCode(this.server.url, this.phone);
            this.resendIn = Math.ceil(sent.resend_after_ms / 1000);
            this.focus = 'code';
            const local = this.server.id === 'local';
            this.setMessage(local ? '验证码已发送。本地服务器不会真的发短信，验证码打印在服务端的终端里。' : '验证码已发送', false);
        } catch (e) {
            const err = e as ApiError;
            if (err.code === 'code_too_soon' && typeof err.data.retry_after_ms === 'number') {
                this.resendIn = Math.ceil(err.data.retry_after_ms / 1000);
                this.focus = 'code';
            }
            this.setMessage(err.message || '发送失败', true);
        }
        this.busy = false;
        if (this.node.isValid) {
            this.render();
        }
    }

    private async submit(): Promise<void> {
        if (this.busy) {
            return;
        }
        if (this.phone.length < 6 || this.code.length === 0) {
            this.setMessage('先填手机号和验证码', true);
            return;
        }
        this.busy = true;
        this.setMessage('正在登录……', false);
        try {
            const result = await login(this.server.url, this.phone, this.code);
            this.host.onLoggedIn(this.server, this.phone, result);
            return;
        } catch (e) {
            this.setMessage((e as ApiError).message || '登录失败', true);
        }
        this.busy = false;
        if (this.node.isValid) {
            this.render();
        }
    }

    private setMessage(msg: string, isError: boolean): void {
        this.message.string = msg;
        this.message.color = isError ? color(C.red) : color(C.inkSoft);
    }

    private render(): void {
        SERVERS.forEach((s, i) => this.serverButtons[i].setKind(s === this.server ? 'green' : 'plain'));
        this.drawField(this.phoneBox, 600, this.focus === 'phone');
        this.drawField(this.codeBox, 360, this.focus === 'code');
        const cursor = (field: Field) => (this.focus === field ? '｜' : '');
        const hasNumber = this.phone !== '' && this.phone !== '+';
        this.phoneLabel.string = hasNumber ? this.phone + cursor('phone') : this.phone + cursor('phone') + ' 手机号（带国家码）';
        this.phoneLabel.color = color(hasNumber ? C.ink : C.inkSoft);
        this.codeLabel.string = this.code.length > 0 || this.focus === 'code' ? this.code + cursor('code') : '验证码';
        this.codeLabel.color = this.code.length > 0 || this.focus === 'code' ? color(C.ink) : color(C.inkSoft);
        this.codeButton.setText(this.resendIn > 0 ? `${this.resendIn} 秒后重发` : '获取验证码');
        this.codeButton.setEnabled(this.resendIn <= 0);
    }

    private drawField(n: Node, w: number, focused: boolean): void {
        const bg = n.getChildByName('bg') || box(n, 'bg');
        bg.setSiblingIndex(0);
        paint(bg, (pen) => {
            pen.roundRect(-w / 2, -44, w, 88, 20);
            pen.fill(C.white);
            pen.stroke(focused ? C.green : C.line, focused ? 5 : 3);
        });
    }
}
