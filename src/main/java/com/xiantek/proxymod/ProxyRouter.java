package com.xiantek.proxymod;

import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelOutboundHandlerAdapter;
import io.netty.channel.ChannelPipeline;
import io.netty.channel.ChannelPromise;
import io.netty.handler.proxy.HttpProxyHandler;
import io.netty.handler.proxy.ProxyHandler;
import io.netty.handler.proxy.Socks4ProxyHandler;
import io.netty.handler.proxy.Socks5ProxyHandler;

import java.net.Inet6Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.SocketAddress;
import java.net.UnknownHostException;

/**
 * Sits at the front of a client pipeline and, once the destination is known, routes the connection
 * through the proxy. If the proxy fails the connection fails: it never falls back to a direct one.
 */
public final class ProxyRouter extends ChannelOutboundHandlerAdapter {
    private final ProxyConfig config;

    private ProxyRouter(ProxyConfig config) {
        this.config = config;
    }

    public static void install(ChannelPipeline pipeline, ProxyConfig config) {
        if (config.isActive()) {
            pipeline.addFirst("proxymod_router", new ProxyRouter(config));
        }
    }

    @Override
    public void connect(ChannelHandlerContext ctx, SocketAddress remote, SocketAddress local, ChannelPromise promise) {
        if (!isLocal(remote)) {
            try {
                ctx.pipeline().addBefore(ctx.name(), "proxymod_proxy", createHandler(config));
            } catch (Exception e) {
                promise.tryFailure(e);
                ctx.close();
                return;
            }
        }
        ctx.connect(remote, local, promise);
    }

    static ProxyHandler createHandler(ProxyConfig config) throws UnknownHostException {
        InetSocketAddress proxy = new InetSocketAddress(InetAddress.getByName(config.host()), config.port());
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
