package com.xiantek.proxymod;

import com.sun.net.httpserver.HttpServer;
import io.netty.bootstrap.Bootstrap;
import io.netty.buffer.Unpooled;
import io.netty.channel.Channel;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import io.netty.channel.ChannelInitializer;
import io.netty.channel.EventLoopGroup;
import io.netty.channel.MultiThreadIoEventLoopGroup;
import io.netty.channel.nio.NioIoHandler;
import io.netty.channel.socket.nio.NioSocketChannel;
import io.netty.handler.proxy.ProxyConnectException;
import io.netty.util.ReferenceCountUtil;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

class ProxyConnectionTest {
    private static final String IP = "198.51.100.7";

    private HttpServer backend;
    private MiniProxy proxy;

    @BeforeEach
    void start() throws Exception {
        backend = HttpServer.create(new InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0);
        backend.createContext("/", exchange -> {
            byte[] body = (IP + "\n").getBytes(StandardCharsets.UTF_8);
            exchange.sendResponseHeaders(200, body.length);
            exchange.getResponseBody().write(body);
            exchange.close();
        });
        backend.start();
        proxy = new MiniProxy(0, backend.getAddress().getPort(), "user", "secret");
    }

    @AfterEach
    void stop() throws Exception {
        proxy.close();
        backend.stop(0);
    }

    private ProxyConfig config(ProxyType type, String username, String password) {
        return new ProxyConfig(true, type, "127.0.0.1", proxy.port(), username, password);
    }

    private static ProxyTester.Result test(ProxyConfig config) throws Exception {
        return ProxyTester.test(config, "ip.example", 80, false).get(20, TimeUnit.SECONDS);
    }

    private static ProxyFailure testFailure(ProxyConfig config) {
        return ProxyFailure.of(assertThrows(ExecutionException.class, () -> test(config)));
    }

    @ParameterizedTest
    @EnumSource(ProxyType.class)
    void testerReportsTheVisibleIp(ProxyType type) throws Exception {
        proxy.only = type;
        ProxyTester.Result result = test(config(type, "user", "secret"));
        assertEquals(IP, result.ip());
        assertEquals(type, result.type());
        assertEquals(List.of("ip.example:80"), proxy.targets);
    }

    @ParameterizedTest
    @EnumSource(ProxyType.class)
    void testerFindsTheRealType(ProxyType real) throws Exception {
        proxy.only = real;
        for (ProxyType chosen : ProxyType.values()) {
            assertEquals(real, test(config(chosen, "user", "secret")).type(), "chosen " + chosen);
        }
    }

    @ParameterizedTest
    @EnumSource(value = ProxyType.class, names = {"SOCKS5", "HTTP"})
    void testerExplainsWrongCredentials(ProxyType real) {
        proxy.only = real;
        for (ProxyType chosen : ProxyType.values()) {
            assertEquals(ProxyFailure.BAD_LOGIN, testFailure(config(chosen, "wrong", "wrong")), "chosen " + chosen);
        }
        assertEquals(ProxyFailure.BAD_LOGIN, testFailure(config(real, "", "")));
        assertTrue(proxy.targets.isEmpty());
    }

    @Test
    void testerExplainsUnreachableProxy() throws Exception {
        proxy.close();
        assertEquals(ProxyFailure.UNREACHABLE, testFailure(config(ProxyType.SOCKS5, "", "")));
    }

    @ParameterizedTest
    @EnumSource(value = ProxyType.class, names = {"SOCKS5", "HTTP"})
    void probeDetectsTheTypeWithoutCredentials(ProxyType real) throws Exception {
        proxy.only = real;
        for (ProxyType chosen : ProxyType.values()) {
            assertEquals(real, ProxyProbe.detect(config(chosen, "user", "secret")).get(5, TimeUnit.SECONDS));
        }
        assertTrue(proxy.targets.isEmpty());
        assertNull(proxy.lastUsername);
    }

    @ParameterizedTest
    @EnumSource(value = ProxyType.class, names = {"SOCKS5", "HTTP"})
    void probeDoesNotWaitForSilentProxies(ProxyType real) throws Exception {
        proxy.only = real;
        proxy.silent = true;
        for (ProxyType chosen : ProxyType.values()) {
            assertEquals(real, ProxyProbe.detect(config(chosen, "", "")).get(1500, TimeUnit.MILLISECONDS));
        }
    }

    @ParameterizedTest
    @EnumSource(ProxyType.class)
    void probeKeepsTheChosenTypeWhenBothOrNoneAnswer(ProxyType chosen) throws Exception {
        if (chosen != ProxyType.SOCKS4) {
            assertEquals(chosen, ProxyProbe.detect(config(chosen, "", "")).get(5, TimeUnit.SECONDS));
        }
        proxy.only = ProxyType.SOCKS4;
        assertEquals(chosen, ProxyProbe.detect(config(chosen, "", "")).get(5, TimeUnit.SECONDS));
    }

    @Test
    void damagedSettingsBlockInsteadOfConnectingDirectly(@TempDir Path dir) throws Exception {
        Path file = dir.resolve("proxymod.json");
        for (String content : List.of("", "{\"enabled\": tr", "not json")) {
            Files.writeString(file, content);
            assertThrows(IOException.class, () -> ProxyConfigFile.load(file), content);
        }
        assertFalse(connect(ProxyConfig.BROKEN, new InetSocketAddress("203.0.113.5", 25565)));
        assertFalse(connect(new ProxyConfig(true, ProxyType.SOCKS5, "1.2.3.4", 99999, "", ""),
                new InetSocketAddress("203.0.113.5", 25565)));
    }

    @Test
    void downloadsDoNotSendTheComputerUserToTheProxy() throws Exception {
        ProxyConfig config = config(ProxyType.SOCKS5, "", "");
        JavaProxy.installAuthenticator(() -> config);
        assertThrows(IOException.class, () -> URI.create("http://203.0.113.5/").toURL()
                .openConnection(JavaProxy.of(config)).getInputStream());
        assertEquals("", proxy.lastUsername);
    }

    @Test
    void explainsRefusalAndTimeout() {
        String prefix = "socks5, none, /1.2.3.4:1080 => /203.0.113.5:25565, ";
        assertEquals(ProxyFailure.REFUSED, ProxyFailure.of(new ProxyConnectException(prefix + "status: FORBIDDEN(2)")));
        assertEquals(ProxyFailure.TIMEOUT, ProxyFailure.of(new ProxyConnectException(prefix + "timeout")));
        assertEquals(ProxyFailure.BROKEN, ProxyFailure.of(new ProxyConnectException(prefix + "disconnected")));
    }

    @ParameterizedTest
    @EnumSource(ProxyType.class)
    void gameConnectionToPublicServerUsesTheProxy(ProxyType type) throws Exception {
        assertTrue(connect(config(type, "user", "secret"), new InetSocketAddress("203.0.113.5", 25565)));
        assertEquals(List.of("203.0.113.5:25565"), proxy.targets);
    }

    @Test
    void gameConnectionDoesNotFallBackToDirect() throws Exception {
        assertFalse(connect(config(ProxyType.SOCKS5, "user", "wrong"), new InetSocketAddress("203.0.113.5", 25565)));
        proxy.close();
        assertFalse(connect(config(ProxyType.SOCKS5, "user", "secret"), new InetSocketAddress("203.0.113.5", 25565)));
    }

    @Test
    void localServerIsReachedDirectly() throws Exception {
        assertTrue(connect(config(ProxyType.SOCKS5, "user", "secret"), backend.getAddress()));
        assertTrue(proxy.targets.isEmpty());
    }

    @ParameterizedTest
    @EnumSource(value = ProxyType.class, names = {"SOCKS5", "HTTP"})
    void resourcePackDownloadsUseTheProxy(ProxyType type) throws Exception {
        ProxyConfig config = config(type, "user", "secret");
        JavaProxy.installAuthenticator(() -> config);
        // java.net sends plain http:// requests to an HTTP proxy without CONNECT; MiniProxy relays only CONNECT.
        String url = type == ProxyType.HTTP ? "https://203.0.113.5/" : "http://203.0.113.5/";
        try (var in = URI.create(url).toURL().openConnection(JavaProxy.of(config)).getInputStream()) {
            in.readAllBytes();
        } catch (IOException e) {
            // The backend does not speak TLS; what matters is that the proxy accepted the tunnel.
            assertEquals(ProxyType.HTTP, type, e::toString);
        }
        assertFalse(proxy.targets.isEmpty());
        assertTrue(proxy.targets.getFirst().startsWith("203.0.113.5:"));
    }

    @Test
    void configSurvivesSaveAndLoad(@TempDir Path dir) throws Exception {
        Path file = dir.resolve("config/proxymod.json");
        assertEquals(ProxyConfig.EMPTY, ProxyConfigFile.load(file));
        ProxyConfig config = config(ProxyType.HTTP, "user", "secret");
        ProxyConfigFile.save(file, config);
        assertEquals(config, ProxyConfigFile.load(file));
        assertFalse(config.toString().contains("secret"));
        try (var files = Files.list(file.getParent())) {
            assertEquals(List.of(file), files.toList());
        }
        if (Files.getFileStore(file).supportsFileAttributeView("posix")) {
            assertEquals("rw-------", PosixFilePermissions.toString(Files.getPosixFilePermissions(file)));
        }
    }

    /** Opens a connection the way the game does and reports whether the server answered. */
    private static boolean connect(ProxyConfig config, InetSocketAddress target) throws Exception {
        EventLoopGroup group = new MultiThreadIoEventLoopGroup(1, NioIoHandler.newFactory());
        CompletableFuture<Boolean> usable = new CompletableFuture<>();
        try {
            new Bootstrap().group(group).channel(NioSocketChannel.class).handler(new ChannelInitializer<Channel>() {
                @Override
                protected void initChannel(Channel channel) {
                    channel.pipeline().addLast(new ChannelInboundHandlerAdapter() {
                        @Override
                        public void channelActive(ChannelHandlerContext ctx) {
                            // Fires before the proxy has answered; Netty queues the write until then.
                            ctx.writeAndFlush(Unpooled.copiedBuffer("GET / HTTP/1.0\r\n\r\n", StandardCharsets.US_ASCII));
                        }

                        @Override
                        public void channelRead(ChannelHandlerContext ctx, Object msg) {
                            ReferenceCountUtil.release(msg);
                            usable.complete(true);
                        }

                        @Override
                        public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) {
                            usable.complete(false);
                        }
                    });
                    ProxyRouter.install(channel.pipeline(), config, Enum::name);
                }
            }).connect(target).addListener(future -> {
                if (!future.isSuccess()) {
                    usable.complete(false);
                }
            });
            return usable.get(10, TimeUnit.SECONDS);
        } finally {
            group.shutdownGracefully(0, 1, TimeUnit.SECONDS);
        }
    }
}
