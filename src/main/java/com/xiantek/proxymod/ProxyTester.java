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
import io.netty.handler.proxy.ProxyConnectionEvent;
import io.netty.handler.proxy.ProxyHandler;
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
    private static final long HANDSHAKE_TIMEOUT_MILLIS = 7000;

    private ProxyTester() {
    }

    /**
     * @param ip     the address the outside world sees
     * @param millis how long it took to open the connection through the proxy
     */
    public record Result(ProxyType type, String ip, long millis) {
    }

    /**
     * Tests the proxy with the chosen type and, when that fails, with the other types. Completes
     * exceptionally when the proxy works with none of them.
     */
    public static CompletableFuture<Result> test(ProxyConfig config) {
        return test(config, HOST, 443, true);
    }

    static CompletableFuture<Result> test(ProxyConfig config, String host, int port, boolean tls) {
        return attempt(config, host, port, tls).exceptionallyCompose(error -> {
            ProxyFailure failure = ProxyFailure.of(error);
            if (failure == ProxyFailure.UNREACHABLE || failure == ProxyFailure.BAD_LOGIN) {
                return CompletableFuture.failedFuture(error);
            }
            ProxyType second = config.type().next();
            CompletableFuture<Result> a = attempt(config.withType(second), host, port, tls);
            CompletableFuture<Result> b = attempt(config.withType(second.next()), host, port, tls);
            return firstSuccess(a, b).exceptionallyCompose(ignored -> {
                // "Wrong password" from the type the proxy really speaks says more than the first error.
                boolean badLogin = isBadLogin(a) || isBadLogin(b);
                return CompletableFuture.failedFuture(!badLogin ? error : isBadLogin(a) ? a.exceptionNow() : b.exceptionNow());
            });
        });
    }

    private static boolean isBadLogin(CompletableFuture<Result> failed) {
        return ProxyFailure.of(failed.exceptionNow()) == ProxyFailure.BAD_LOGIN;
    }

    /** Fails only after both have failed. */
    private static CompletableFuture<Result> firstSuccess(CompletableFuture<Result> a, CompletableFuture<Result> b) {
        CompletableFuture<Result> first = new CompletableFuture<>();
        a.thenAccept(first::complete);
        b.thenAccept(first::complete);
        CompletableFuture.allOf(a, b).exceptionally(error -> {
            if (a.isCompletedExceptionally() && b.isCompletedExceptionally()) {
                first.completeExceptionally(error);
            }
            return null;
        });
        return first;
    }

    private static CompletableFuture<Result> attempt(ProxyConfig config, String host, int port, boolean tls) {
        CompletableFuture<Result> result = new CompletableFuture<>();
        EventLoopGroup group = new MultiThreadIoEventLoopGroup(1, NioIoHandler.newFactory());
        new Bootstrap()
                .group(group)
                .channel(NioSocketChannel.class)
                // Leave the DNS lookup of the test host to the proxy.
                .resolver(NoopAddressResolverGroup.INSTANCE)
                .handler(new ChannelInitializer<SocketChannel>() {
                    @Override
                    protected void initChannel(SocketChannel channel) throws Exception {
                        ProxyHandler proxy = ProxyRouter.createHandler(config);
                        proxy.setConnectTimeoutMillis(HANDSHAKE_TIMEOUT_MILLIS);
                        channel.pipeline().addLast(proxy);
                        if (tls) {
                            SslContext ssl = SslContextBuilder.forClient().endpointIdentificationAlgorithm("HTTPS").build();
                            channel.pipeline().addLast(ssl.newHandler(channel.alloc(), host, port));
                        }
                        channel.pipeline().addLast(new HttpClientCodec(), new HttpObjectAggregator(8192),
                                new ResponseHandler(config.type(), host, result));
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
        return result.orTimeout(10, TimeUnit.SECONDS)
                .whenComplete((ip, error) -> group.shutdownGracefully(0, 1, TimeUnit.SECONDS));
    }

    private static final class ResponseHandler extends SimpleChannelInboundHandler<FullHttpResponse> {
        private final long start = System.nanoTime();
        private final ProxyType type;
        private final String host;
        private final CompletableFuture<Result> result;
        private long millis;

        private ResponseHandler(ProxyType type, String host, CompletableFuture<Result> result) {
            this.type = type;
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
        public void userEventTriggered(ChannelHandlerContext ctx, Object event) {
            if (event instanceof ProxyConnectionEvent) {
                millis = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - start);
            }
            ctx.fireUserEventTriggered(event);
        }

        @Override
        protected void channelRead0(ChannelHandlerContext ctx, FullHttpResponse response) {
            if (response.status().code() == 200) {
                result.complete(new Result(type, response.content().toString(StandardCharsets.UTF_8).trim(), millis));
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
