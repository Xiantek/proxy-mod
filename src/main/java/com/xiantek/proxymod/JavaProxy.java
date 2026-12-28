package com.xiantek.proxymod;

import java.net.Authenticator;
import java.net.InetSocketAddress;
import java.net.PasswordAuthentication;
import java.net.Proxy;
import java.util.function.Supplier;

/** The configured proxy for code that uses java.net (server resource pack downloads) instead of Netty. */
public final class JavaProxy {
    private JavaProxy() {
    }

    public static Proxy of(ProxyConfig config) {
        Proxy.Type type = config.type() == ProxyType.HTTP ? Proxy.Type.HTTP : Proxy.Type.SOCKS;
        return new Proxy(type, new InetSocketAddress(config.host(), config.port()));
    }

    static void installAuthenticator(Supplier<ProxyConfig> configs) {
        // Java refuses username/password for HTTP proxies on https:// URLs unless this is cleared.
        if (System.getProperty("jdk.http.auth.tunneling.disabledSchemes") == null) {
            System.setProperty("jdk.http.auth.tunneling.disabledSchemes", "");
        }
        Authenticator.setDefault(new Authenticator() {
            @Override
            protected PasswordAuthentication getPasswordAuthentication() {
                ProxyConfig config = configs.get();
                // Only ever hand the credentials to the proxy itself, never to a web server.
                if (config.isActive() && config.hasCredentials()
                        && config.host().equalsIgnoreCase(getRequestingHost())
                        && config.port() == getRequestingPort()) {
                    return new PasswordAuthentication(config.username(), config.password().toCharArray());
                }
                return null;
            }
        });
    }
}
