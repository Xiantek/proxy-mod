package com.xiantek.proxymod;

import java.net.InetAddress;
import java.net.UnknownHostException;
import java.util.concurrent.TimeUnit;

/** Remembers the address of the proxy's host name, so that joining a server does not wait for DNS. */
final class ProxyHost {
    private static final long MAX_AGE_NANOS = TimeUnit.MINUTES.toNanos(10);

    private record Entry(String host, InetAddress address, long time) {
    }

    private static volatile Entry cached;

    private ProxyHost() {
    }

    static InetAddress resolve(String host) throws UnknownHostException {
        Entry entry = cached;
        if (entry != null && entry.host.equals(host) && System.nanoTime() - entry.time < MAX_AGE_NANOS) {
            return entry.address;
        }
        InetAddress address = InetAddress.getByName(host);
        cached = new Entry(host, address, System.nanoTime());
        return address;
    }

    /** Looks the host up in the background. */
    static void prepare(ProxyConfig config) {
        if (config.enabled() && config.isUsable()) {
            Thread.ofVirtual().start(() -> {
                try {
                    resolve(config.host());
                } catch (UnknownHostException e) {
                    // Reported when a connection is actually attempted.
                }
            });
        }
    }

    /** The proxy may have moved to another address. */
    static void forget() {
        cached = null;
    }
}
