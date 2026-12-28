package com.xiantek.proxymod;

public enum ProxyType {
    SOCKS5,
    SOCKS4,
    HTTP;

    public ProxyType next() {
        return values()[(ordinal() + 1) % values().length];
    }
}
