package com.xiantek.proxymod;

import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelOutboundHandlerAdapter;
import io.netty.channel.ChannelPipeline;
import io.netty.channel.ChannelPromise;
import io.netty.handler.proxy.HttpProxyHandler;
import io.netty.handler.proxy.ProxyHandler;
import io.netty.handler.proxy.Socks4ProxyHandler;
import io.netty.handler.proxy.Socks5ProxyHandler;

import java.net.ConnectException;
import java.net.Inet6Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.net.UnknownHostException;
import java.util.function.Function;

/**
 * Sits at the front of a client pipeline and, once the destination is known, routes the connection
 * through the proxy. If the proxy fails the connection fails: it never falls back to a direct one.
 */
public final class ProxyRouter extends ChannelOutboundHandlerAdapter {
    /** Netty would wait 30 seconds for a dead proxy. */
    private static final int CONNECT_TIMEOUT_MILLIS = 8000;

    private final ProxyConfig config;
    private final Function<ProxyFailure, String> describe;

    private ProxyRouter(ProxyConfig config, Function<ProxyFailure, String> describe) {
        this.config = config;
        this.describe = describe;
    }

    /** @param describe turns the reason into the text the player sees when the proxy cannot be reached */
    public static void install(ChannelPipeline pipeline, ProxyConfig config, Function<ProxyFailure, String> describe) {
        if (config.enabled()) {
            pipeline.addFirst("proxymod_router", new ProxyRouter(config, describe));
        }
    }

    @Override
    public void connect(ChannelHandlerContext ctx, SocketAddress remote, SocketAddress local, ChannelPromise promise) {
        if (isLocal(remote)) {
            ctx.connect(remote, local, promise);
            return;
        }
        if (!config.isUsable()) {
            fail(promise, ProxyFailure.NOT_CONFIGURED);
            ctx.close();
            return;
        }
        try {
            ctx.pipeline().addBefore(ctx.name(), "proxymod_proxy", createHandler(config));
        } catch (Exception e) {
            fail(promise, ProxyFailure.of(e));
            ctx.close();
            return;
        }
        ctx.channel().config().setConnectTimeoutMillis(CONNECT_TIMEOUT_MILLIS);
        ctx.connect(remote, local, ctx.newPromise().addListener(future -> {
            if (future.isSuccess()) {
                promise.trySuccess();
            } else {
                ProxyHost.forget();
                fail(promise, ProxyFailure.of(future.cause()));
            }
        }));
    }

    private void fail(ChannelPromise promise, ProxyFailure failure) {
        // No cause on purpose: the game would show the text of the cause instead of this one.
        promise.tryFailure(new ConnectException(describe.apply(failure)));
    }

    static ProxyHandler createHandler(ProxyConfig config) throws UnknownHostException {
        InetSocketAddress proxy = new InetSocketAddress(ProxyHost.resolve(config.host()), config.port());
        boolean auth = config.hasCredentials();
        return switch (config.type()) {
            case SOCKS5 -> auth
                    ? new Socks5ProxyHandler(proxy, config.username(), config.password())
                    : new Socks5ProxyHandler(proxy);
            case SOCKS4 -> auth ? new Socks4ProxyHandler(proxy, config.username()) : new Socks4ProxyHandler(proxy);
            case HTTP -> auth
                    ? new HttpProxyHandler(proxy, config.username(), config.password())
                    : new HttpProxyHandler(proxy);
        };
    }

    /** Servers on this computer or in the home network cannot be reached through a remote proxy. */
    static boolean isLocal(SocketAddress address) {
        if (!(address instanceof InetSocketAddress inet)) {
            return true;
        }
        InetAddress ip = inet.getAddress();
        if (ip == null) {
            return false;
        }
        boolean uniqueLocalV6 = ip instanceof Inet6Address && (ip.getAddress()[0] & 0xFE) == 0xFC;
        return ip.isLoopbackAddress() || ip.isAnyLocalAddress() || ip.isSiteLocalAddress()
                || ip.isLinkLocalAddress() || uniqueLocalV6;
    }
}
