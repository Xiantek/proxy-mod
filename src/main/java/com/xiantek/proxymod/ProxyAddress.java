package com.xiantek.proxymod;

import java.util.Locale;

/**
 * Parses the formats proxy sellers commonly hand out:
 * {@code host:port}, {@code host:port:user:pass}, {@code user:pass@host:port},
 * each optionally prefixed with {@code socks5://}, {@code socks4://} or {@code http://}.
 *
 * @param type     type given by the scheme, or null when there was none
 * @param username username contained in the address, or null when there was none
 * @param password password contained in the address, or null when there was none
 */
public record ProxyAddress(ProxyType type, String host, int port, String username, String password) {
    public static ProxyAddress parse(String input) {
        String rest = input.trim();
        ProxyType type = null;

        int scheme = rest.indexOf("://");
        if (scheme >= 0) {
            type = switch (rest.substring(0, scheme).toLowerCase(Locale.ROOT)) {
                case "socks5", "socks5h", "socks" -> ProxyType.SOCKS5;
                case "socks4", "socks4a" -> ProxyType.SOCKS4;
                case "http" -> ProxyType.HTTP;
                default -> throw new IllegalArgumentException("Unknown proxy scheme");
            };
            rest = rest.substring(scheme + 3);
        }
        if (rest.endsWith("/")) {
            rest = rest.substring(0, rest.length() - 1);
        }

        String username = null;
        String password = null;
        int at = rest.lastIndexOf('@');
        if (at >= 0) {
            String credentials = rest.substring(0, at);
            int colon = credentials.indexOf(':');
            username = colon < 0 ? credentials : credentials.substring(0, colon);
            password = colon < 0 ? "" : credentials.substring(colon + 1);
            rest = rest.substring(at + 1);
        }

        String host;
        String tail;
        if (rest.startsWith("[")) {
            int end = rest.indexOf("]:");
            if (end < 0) {
                throw new IllegalArgumentException("Missing port");
            }
            host = rest.substring(1, end);
            tail = rest.substring(end + 2);
        } else {
            int colon = rest.indexOf(':');
            if (colon < 0) {
                throw new IllegalArgumentException("Missing port");
            }
            host = rest.substring(0, colon);
            tail = rest.substring(colon + 1);
        }

        String[] parts = tail.split(":", 3);
        if (parts.length > 1) {
            if (at >= 0 || parts.length != 3) {
                throw new IllegalArgumentException("Malformed address");
            }
            username = parts[1];
            password = parts[2];
        }

        if (host.isEmpty() || host.chars().anyMatch(c -> Character.isWhitespace(c) || c == '/')) {
            throw new IllegalArgumentException("Malformed host");
        }
        int port;
        try {
            port = Integer.parseInt(parts[0]);
        } catch (NumberFormatException e) {
            throw new IllegalArgumentException("Malformed port", e);
        }
        if (port < 1 || port > 65535) {
            throw new IllegalArgumentException("Port out of range");
        }
        return new ProxyAddress(type, host, port, username, password);
    }
}
