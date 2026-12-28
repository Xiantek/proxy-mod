package com.xiantek.proxymod;

import io.netty.handler.proxy.ProxyConnectException;

import java.net.SocketException;
import java.net.UnknownHostException;
import java.util.concurrent.TimeoutException;

/** Why a connection through the proxy failed, in words a player can act on. */
public enum ProxyFailure {
    NOT_CONFIGURED("The proxy settings are damaged, enter the proxy again",
            "Ustawienia proxy są uszkodzone, wpisz proxy jeszcze raz"),
    UNREACHABLE("Cannot reach the proxy, check its address and port",
            "Nie można połączyć się z proxy, sprawdź adres i port"),
    BAD_LOGIN("The proxy rejected the username or password",
            "Proxy odrzuciło login lub hasło"),
    REFUSED("The proxy could not reach the server, it may block its port",
            "Proxy nie połączyło się z serwerem, może blokować jego port"),
    TIMEOUT("The proxy did not answer in time, it is slow or of another type",
            "Proxy nie odpowiedziało na czas, jest wolne lub innego typu"),
    BROKEN("The proxy dropped the connection, check its type",
            "Proxy zerwało połączenie, sprawdź jego typ");

    public final String english;
    public final String polish;

    ProxyFailure(String english, String polish) {
        this.english = english;
        this.polish = polish;
    }

    public static ProxyFailure of(Throwable error) {
        for (Throwable t = error; t != null; t = t.getCause()) {
            if (t instanceof ProxyConnectException) {
                return ofProxyMessage(String.valueOf(t.getMessage()));
            }
            if (t instanceof TimeoutException) {
                return TIMEOUT;
            }
            if (t instanceof UnknownHostException || t instanceof SocketException) {
                return UNREACHABLE;
            }
        }
        return BROKEN;
    }

    /** Netty offers no error codes, only the fixed phrases of the proxy handlers bundled with this mod. */
    private static ProxyFailure ofProxyMessage(String message) {
        if (message.contains("authStatus: ") || message.contains("authMethod: ")
                || message.contains("status: 407") || message.contains("status: IDENTD")) {
            return BAD_LOGIN;
        }
        if (message.endsWith("timeout")) {
            return TIMEOUT;
        }
        return message.contains("status: ") ? REFUSED : BROKEN;
    }
}
