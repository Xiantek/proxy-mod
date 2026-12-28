package com.xiantek.proxymod;

/** Immutable proxy settings. Empty username/password mean "no authentication". */
public record ProxyConfig(boolean enabled, ProxyType type, String host, int port, String username, String password) {
    public static final ProxyConfig EMPTY = new ProxyConfig(false, ProxyType.SOCKS5, "", 0, "", "");
    /** Used when the stored settings are unreadable: enabled but unusable, which blocks connections. */
    static final ProxyConfig BROKEN = new ProxyConfig(true, ProxyType.SOCKS5, "", 0, "", "");

    public ProxyConfig {
        type = type == null ? ProxyType.SOCKS5 : type;
        host = host == null ? "" : host;
        port = port < 0 || port > 65535 ? 0 : port;
        username = username == null ? "" : username;
        password = password == null ? "" : password;
    }

    /** When the proxy is enabled but not usable, connections must be refused instead of made directly. */
    public boolean isUsable() {
        return !host.isEmpty() && port > 0;
    }

    public boolean hasCredentials() {
        return !username.isEmpty();
    }

    public ProxyConfig withType(ProxyType newType) {
        return new ProxyConfig(enabled, newType, host, port, username, password);
    }

    /** host:port as shown in the address field; IPv6 hosts are bracketed. */
    public String address() {
        if (host.isEmpty()) {
            return "";
        }
        return (host.indexOf(':') >= 0 ? "[" + host + "]" : host) + ":" + port;
    }

    /** The password must never end up in a log file. */
    @Override
    public String toString() {
        return "ProxyConfig[enabled=" + enabled + ", type=" + type + ", address=" + address() + "]";
    }
}
