package com.xiantek.proxymod;

import java.io.IOException;
import java.net.ConnectException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Proxy;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

/**
 * Finds out which protocol a proxy speaks by greeting it. This takes a single round trip, contacts
 * nobody but the proxy and does not send the username or password.
 */
final class ProxyProbe {
    private static final int TIMEOUT_MILLIS = 4000;
    /** How long the chosen type may still answer once the other one has. */
    private static final int GRACE_MILLIS = 300;
    private static final byte[] SOCKS5_GREETING = {5, 2, 0, 2};

    private enum Answer { YES, NO, UNREACHABLE }

    private ProxyProbe() {
    }

    /**
     * Completes with the detected type, or with the configured one when the proxy answers neither greeting
     * (SOCKS4 has none). Completes exceptionally when the proxy cannot be reached at all.
     */
    static CompletableFuture<ProxyType> detect(ProxyConfig config) {
        // A proxy can speak both, so the chosen type gets the first say.
        ProxyType first = config.type() == ProxyType.HTTP ? ProxyType.HTTP : ProxyType.SOCKS5;
        ProxyType second = first == ProxyType.HTTP ? ProxyType.SOCKS5 : ProxyType.HTTP;
        CompletableFuture<Answer> firstAnswer = ask(config, first);
        CompletableFuture<Answer> secondAnswer = ask(config, second);
        CompletableFuture<ProxyType> result = new CompletableFuture<>();
        firstAnswer.thenAccept(a -> {
            if (a == Answer.YES) {
                result.complete(first);
            }
        });
        secondAnswer.thenAcceptAsync(b -> {
            // Many proxies stay silent when greeted in the wrong protocol, so do not wait for a timeout.
            if (b == Answer.YES) {
                result.complete(second);
            }
        }, CompletableFuture.delayedExecutor(GRACE_MILLIS, TimeUnit.MILLISECONDS));
        firstAnswer.thenAcceptBoth(secondAnswer, (a, b) -> {
            if (a == Answer.UNREACHABLE && b == Answer.UNREACHABLE) {
                result.completeExceptionally(new ConnectException("Proxy unreachable"));
            } else if (a != Answer.YES) {
                result.complete(b == Answer.YES ? second : config.type());
            }
        });
        return result;
    }

    private static CompletableFuture<Answer> ask(ProxyConfig config, ProxyType type) {
        return CompletableFuture.supplyAsync(() -> speaks(config, type), task -> Thread.ofVirtual().start(task));
    }

    private static Answer speaks(ProxyConfig config, ProxyType type) {
        try (Socket socket = new Socket(Proxy.NO_PROXY)) {
            try {
                InetAddress address = ProxyHost.resolve(config.host());
                socket.connect(new InetSocketAddress(address, config.port()), TIMEOUT_MILLIS);
            } catch (IOException e) {
                return Answer.UNREACHABLE;
            }
            socket.setSoTimeout(TIMEOUT_MILLIS);
            boolean yes;
            if (type == ProxyType.SOCKS5) {
                socket.getOutputStream().write(SOCKS5_GREETING);
                yes = socket.getInputStream().read() == 5;
            } else {
                String request = "OPTIONS * HTTP/1.1\r\nHost: " + config.address() + "\r\nConnection: close\r\n\r\n";
                socket.getOutputStream().write(request.getBytes(StandardCharsets.US_ASCII));
                yes = new String(socket.getInputStream().readNBytes(5), StandardCharsets.US_ASCII).equals("HTTP/");
            }
            return yes ? Answer.YES : Answer.NO;
        } catch (IOException e) {
            return Answer.NO;
        }
    }
}
