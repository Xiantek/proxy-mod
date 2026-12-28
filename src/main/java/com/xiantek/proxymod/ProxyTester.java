package com.xiantek.proxymod;

import io.netty.bootstrap.Bootstrap;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInitializer;
import io.netty.channel.EventLoopGroup;
import io.netty.channel.MultiThreadIoEventLoopGroup;
import io.netty.channel.SimpleChannelInboundHandler;
import io.netty.channel.nio.NioIoHandler;
import io.netty.channel.socket.SocketChannel;
import io.netty.channel.socket.nio.NioSocketChannel;
import io.netty.handler.codec.http.DefaultFullHttpRequest;
import io.netty.handler.codec.http.FullHttpResponse;
import io.netty.handler.codec.http.HttpClientCodec;
import io.netty.handler.codec.http.HttpHeaderNames;
import io.netty.handler.codec.http.HttpHeaderValues;
import io.netty.handler.codec.http.HttpMethod;
import io.netty.handler.codec.http.HttpObjectAggregator;
import io.netty.handler.codec.http.HttpVersion;
import io.netty.handler.ssl.SslContext;
import io.netty.handler.ssl.SslContextBuilder;
import io.netty.resolver.NoopAddressResolverGroup;

import java.io.IOException;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

/** Asks a public "what is my IP" service through the proxy, using the same handlers as the game connection. */
public final class ProxyTester {
    private static final String HOST = "checkip.amazonaws.com";

    private ProxyTester() {
    }

    /** Completes with the IP address the outside world sees, or exceptionally when the proxy does not work. */
    public static CompletableFuture<String> visibleIp(ProxyConfig config) {
        return visibleIp(config, HOST, 443, true);
    }

    static CompletableFuture<String> visibleIp(ProxyConfig config, String host, int port, boolean tls) {
        CompletableFuture<String> result = new CompletableFuture<>();
        EventLoopGroup group = new MultiThreadIoEventLoopGroup(1, NioIoHandler.newFactory());
        new Bootstrap()
                .group(group)
                .channel(NioSocketChannel.class)
                // Leave the DNS lookup of the test host to the proxy.
                .resolver(NoopAddressResolverGroup.INSTANCE)
                .handler(new ChannelInitializer<SocketChannel>() {
                    @Override
                    protected void initChannel(SocketChannel channel) throws Exception {
                        channel.pipeline().addLast(ProxyRouter.createHandler(config));
                        if (tls) {
                            SslContext ssl = SslContextBuilder.forClient().endpointIdentificationAlgorithm("HTTPS").build();
                            channel.pipeline().addLast(ssl.newHandler(channel.alloc(), host, port));
                        }
                        channel.pipeline().addLast(new HttpClientCodec(), new HttpObjectAggregator(8192),
                                new ResponseHandler(host, result));
                    }

                    @Override
                    public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) {
                        result.completeExceptionally(cause);
                        ctx.close();
                    }
                })
                .connect(InetSocketAddress.createUnresolved(host, port))
                .addListener(future -> {
                    if (!future.isSuccess()) {
                        result.completeExceptionally(future.cause());
                    }
                });
        return result.orTimeout(15, TimeUnit.SECONDS)
                .whenComplete((ip, error) -> group.shutdownGracefully(0, 1, TimeUnit.SECONDS));
    }

    private static final class ResponseHandler extends SimpleChannelInboundHandler<FullHttpResponse> {
        private final String host;
        private final CompletableFuture<String> result;

        private ResponseHandler(String host, CompletableFuture<String> result) {
            this.host = host;
            this.result = result;
        }

        @Override
        public void channelActive(ChannelHandlerContext ctx) {
            DefaultFullHttpRequest request = new DefaultFullHttpRequest(HttpVersion.HTTP_1_1, HttpMethod.GET, "/");
            request.headers().set(HttpHeaderNames.HOST, host);
            request.headers().set(HttpHeaderNames.CONNECTION, HttpHeaderValues.CLOSE);
            ctx.writeAndFlush(request);
        }

        @Override
        protected void channelRead0(ChannelHandlerContext ctx, FullHttpResponse response) {
            if (response.status().code() == 200) {
                result.complete(response.content().toString(StandardCharsets.UTF_8).trim());
            } else {
                result.completeExceptionally(new IOException("HTTP " + response.status().code()));
            }
            ctx.close();
        }

        @Override
        public void channelInactive(ChannelHandlerContext ctx) {
            result.completeExceptionally(new IOException("Connection closed"));
        }

        @Override
        public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) {
            result.completeExceptionally(cause);
            ctx.close();
        }
    }
}
