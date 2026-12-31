// What a script finds beside the language when it asks: the parts of the web that people know from
// browsers, as far as a plugin needs them. `ask` and the others come from `script.rs`.
(ask, textOf, bytesOf, encode, decode, print, startOf) => {
    const define = (all) => {
        for (const [name, value] of Object.entries(all)) {
            Object.defineProperty(globalThis, name, {
                value,
                writable: true,
                configurable: true,
            });
        }
    };
    const pairs = (from) => {
        if (from == null) return [];
        if (typeof from[Symbol.iterator] === "function") return [...from];
        return Object.entries(from);
    };

    class Headers {
        #all = new Map();
        constructor(from) {
            for (const [name, value] of pairs(from)) this.append(name, value);
        }
        append(name, value) {
            const had = this.get(name);
            this.set(name, had === null ? value : `${had}, ${value}`);
        }
        set(name, value) {
            this.#all.set(String(name).toLowerCase(), String(value).trim());
        }
        get(name) {
            return this.#all.get(String(name).toLowerCase()) ?? null;
        }
        has(name) {
            return this.#all.has(String(name).toLowerCase());
        }
        delete(name) {
            this.#all.delete(String(name).toLowerCase());
        }
        forEach(call) {
            for (const [name, value] of this) call(value, name, this);
        }
        entries() {
            return [...this.#all].sort(([a], [b]) => (a < b ? -1 : 1))[Symbol.iterator]();
        }
        keys() {
            return [...this].map(([name]) => name)[Symbol.iterator]();
        }
        values() {
            return [...this].map(([, value]) => value)[Symbol.iterator]();
        }
        [Symbol.iterator]() {
            return this.entries();
        }
    }

    // As forms write it: a space is `+`.
    const toForm = (text) =>
        encodeURIComponent(String(text).toWellFormed())
            .replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase())
            .replaceAll("%20", "+");
    const fromForm = (text) => {
        const plain = text.replaceAll("+", " ");
        try {
            return decodeURIComponent(plain);
        } catch {
            return plain;
        }
    };

    class URLSearchParams {
        #all = [];
        #changed = () => {};
        constructor(from = "", changed) {
            if (typeof from === "string") {
                for (const pair of from.replace(/^\?/, "").split("&")) {
                    if (!pair) continue;
                    const [name, ...value] = pair.split("=");
                    this.#all.push([fromForm(name), fromForm(value.join("="))]);
                }
            } else {
                this.#all = pairs(from).map(([name, value]) => [String(name), String(value)]);
            }
            if (changed) this.#changed = changed;
        }
        append(name, value) {
            this.#all.push([String(name), String(value)]);
            this.#changed();
        }
        set(name, value) {
            const at = this.#all.findIndex(([its]) => its === String(name));
            if (at < 0) return this.append(name, value);
            this.#all = this.#all.filter(([its], i) => i <= at || its !== String(name));
            this.#all[at][1] = String(value);
            this.#changed();
        }
        delete(name) {
            this.#all = this.#all.filter(([its]) => its !== String(name));
            this.#changed();
        }
        get(name) {
            return this.#all.find(([its]) => its === String(name))?.[1] ?? null;
        }
        getAll(name) {
            return this.#all.filter(([its]) => its === String(name)).map(([, value]) => value);
        }
        has(name) {
            return this.#all.some(([its]) => its === String(name));
        }
        sort() {
            this.#all.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
            this.#changed();
        }
        forEach(call) {
            for (const [name, value] of this.#all) call(value, name, this);
        }
        entries() {
            return this.#all.map((pair) => [...pair])[Symbol.iterator]();
        }
        keys() {
            return this.#all.map(([name]) => name)[Symbol.iterator]();
        }
        values() {
            return this.#all.map(([, value]) => value)[Symbol.iterator]();
        }
        get size() {
            return this.#all.length;
        }
        [Symbol.iterator]() {
            return this.entries();
        }
        toString() {
            return this.#all.map(([name, value]) => `${toForm(name)}=${toForm(value)}`).join("&");
        }
    }

    // Only for http and https, which are all that `fetch` can ask.
    const WHOLE = /^(https?):\/\/([^/?#@\\\s]+)(\/[^?#]*)?(\?[^#]*)?(#.*)?$/i;
    const escaped = (text) => encodeURI(text.toWellFormed()).replace(/%25([0-9a-f]{2})/gi, "%$1");
    const straight = (path) => {
        const parts = [];
        const all = path.split("/").slice(1);
        all.forEach((part, i) => {
            const isLast = i === all.length - 1;
            if (part === "..") parts.pop();
            if (part !== "." && part !== "..") parts.push(part);
            else if (isLast) parts.push("");
        });
        return "/" + parts.join("/");
    };

    class URL {
        #params;
        #query = "";
        constructor(url, base) {
            let text = String(url).trim();
            if (!/^[a-z][a-z0-9+.-]*:/i.test(text) && base !== undefined) {
                const { protocol, host, pathname, search } = new URL(base);
                if (text.startsWith("//")) text = protocol + text;
                else if (text.startsWith("/")) text = `${protocol}//${host}${text}`;
                else if (text.startsWith("?")) text = `${protocol}//${host}${pathname}${text}`;
                else if (text === "" || text.startsWith("#"))
                    text = `${protocol}//${host}${pathname}${search}${text}`;
                else text = `${protocol}//${host}${pathname.replace(/[^/]*$/, "")}${text}`;
            }
            const parts = WHOLE.exec(text);
            if (!parts) throw new TypeError(`not an http or https address: ${text}`);
            const [, scheme, host, path, search = "", hash = ""] = parts;
            this.protocol = scheme.toLowerCase() + ":";
            this.host = host.toLowerCase().replace(this.protocol === "https:" ? /:443$/ : /:80$/, "");
            this.pathname = straight(escaped(path || "/"));
            this.search = search;
            this.hash = hash === "#" ? "" : escaped(hash);
        }
        get search() {
            return this.#query && `?${this.#query}`;
        }
        set search(search) {
            this.#query = escaped(String(search).replace(/^\?/, ""));
            this.#params = new URLSearchParams(this.#query, () => {
                this.#query = this.#params.toString();
            });
        }
        get searchParams() {
            return this.#params;
        }
        get hostname() {
            return this.host.replace(/:\d+$/, "");
        }
        get port() {
            return /:(\d+)$/.exec(this.host)?.[1] ?? "";
        }
        get origin() {
            return `${this.protocol}//${this.host}`;
        }
        get href() {
            return this.origin + this.pathname + this.search + this.hash;
        }
        toString() {
            return this.href;
        }
        toJSON() {
            return this.href;
        }
        static canParse(url, base) {
            try {
                return Boolean(new URL(url, base));
            } catch {
                return false;
            }
        }
    }

    class TextEncoder {
        encoding = "utf-8";
        encode(text = "") {
            return new Uint8Array(encode(String(text)));
        }
    }
    const bufferOf = (bytes) =>
        ArrayBuffer.isView(bytes)
            ? bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)
            : bytes;
    class TextDecoder {
        constructor(encoding = "utf-8") {
            this.encoding = String(encoding).toLowerCase();
        }
        decode(bytes = new ArrayBuffer(0)) {
            return decode(bufferOf(bytes), this.encoding);
        }
    }

    const SIGNS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const btoa = (text) => {
        text = String(text);
        let out = "";
        for (let i = 0; i < text.length; i += 3) {
            const [a, b, c] = [0, 1, 2].map((n) => text.charCodeAt(i + n));
            if (a > 255 || b > 255 || c > 255) {
                throw new TypeError("btoa: use `new TextEncoder()` for letters outside of Latin 1");
            }
            const all = (a << 16) | (b << 8) | c;
            const four = [18, 12, 6, 0].map((by) => SIGNS[(all >> by) & 63]);
            if (Number.isNaN(b)) four[2] = "=";
            if (Number.isNaN(c)) four[3] = "=";
            out += four.join("");
        }
        return out;
    };
    const atob = (text) => {
        const signs = String(text).replace(/\s/g, "").replace(/={1,2}$/, "");
        let [out, all, bits] = ["", 0, 0];
        for (const sign of signs) {
            const value = SIGNS.indexOf(sign);
            if (value < 0) throw new TypeError("atob: this is not base64");
            all = ((all << 6) | value) & 0xffffff;
            bits += 6;
            if (bits >= 8) {
                bits -= 8;
                out += String.fromCharCode((all >> bits) & 255);
            }
        }
        return out;
    };

    class Response {
        #body;
        constructor({ status, url, headers, body, picture }) {
            this.status = status;
            this.ok = status >= 200 && status < 300;
            this.url = url;
            this.headers = new Headers(headers);
            this.#body = { body, picture };
        }
        async text() {
            return textOf(this.#bytes());
        }
        async json() {
            const text = await this.text();
            try {
                return JSON.parse(text);
            } catch {
                throw new SyntaxError(`the answer is no JSON: ${JSON.stringify(startOf(text))}`);
            }
        }
        async arrayBuffer() {
            return bytesOf(this.#bytes());
        }
        async bytes() {
            return new Uint8Array(await this.arrayBuffer());
        }
        // A name for `<img src>`. The program keeps the picture itself.
        async picture() {
            const { picture } = this.#body;
            if (picture === undefined) {
                const kind = this.headers.get("content-type") ?? "of no known type";
                throw new TypeError(
                    `the answer is no JPEG or PNG: status ${this.status}, ${kind}`,
                );
            }
            return picture;
        }
        #bytes() {
            if (this.#body.picture !== undefined) {
                throw new TypeError("the answer is a picture: use `picture()`");
            }
            return this.#body.body;
        }
    }

    const fetch = (url, options = {}) =>
        new Promise((resolve, reject) => {
            const headers = new Headers(options.headers);
            let { body = null } = options;
            if (body instanceof URLSearchParams) {
                body = body.toString();
                if (!headers.has("content-type")) {
                    headers.set("content-type", "application/x-www-form-urlencoded;charset=UTF-8");
                }
            } else if (typeof body === "string") {
                if (!headers.has("content-type")) {
                    headers.set("content-type", "text/plain;charset=UTF-8");
                }
            } else if (body !== null && !ArrayBuffer.isView(body) && !(body instanceof ArrayBuffer)) {
                throw new TypeError("fetch: a body is a text or bytes; use `JSON.stringify`");
            }
            const method = String(options.method ?? "GET").toUpperCase();
            if (body !== null && (method === "GET" || method === "HEAD")) {
                throw new TypeError(`fetch: ${method} cannot have a body`);
            }
            const { href, hash } = new URL(url);
            const address = href.slice(0, href.length - hash.length);
            const bytes = body === null ? null : typeof body === "string" ? encode(body) : bufferOf(body);
            const answer = ask(address, method, JSON.stringify([...headers]), bytes);
            if (answer == null) return; // it waits until the script runs again
            const { failed, ...came } = JSON.parse(answer);
            if (failed === undefined) resolve(new Response(came));
            else reject(new TypeError(failed));
        });

    const line = (all) =>
        all
            .map((value) => {
                if (typeof value === "string") return value;
                if (value instanceof Error) return `${value.name}: ${value.message}`;
                try {
                    return JSON.stringify(value) ?? String(value);
                } catch {
                    return String(value);
                }
            })
            .join(" ");
    const log = (...all) => print(line(all));
    const console = { log, info: log, warn: log, error: log, debug: log };

    define({
        fetch,
        Headers,
        Response,
        URL,
        URLSearchParams,
        TextEncoder,
        TextDecoder,
        btoa,
        atob,
        console,
    });
}
